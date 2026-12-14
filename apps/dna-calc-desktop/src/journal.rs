//! WebView2 may disappear as soon as WM_CLOSE returns, before a posted message runs.
//! Record the accepted close in the profile. On startup the page compares it with the
//! owner of its current journal before parking anything for recovery.
use std::path::{Path, PathBuf};

pub(crate) struct DesktopSession {
    path: PathBuf,
    id: String,
}

impl DesktopSession {
    pub(crate) fn new(profile: &Path) -> Self {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        Self {
            path: profile.join("dna-journal-closed"),
            id: format!("{}-{stamp}", std::process::id()),
        }
    }

    pub(crate) fn startup_script(&self) -> String {
        let closed = std::fs::read_to_string(&self.path)
            .ok()
            .filter(|id| id.len() <= 64 && id.bytes().all(|c| c.is_ascii_digit() || c == b'-'));
        format!(
            "window.__dnaDesktopSession='{}';window.__dnaDesktopClosed={};",
            self.id,
            serde_json::json!(closed)
        )
    }

    pub(crate) fn closed(&self) -> std::io::Result<()> {
        std::fs::write(&self.path, &self.id)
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
            DesktopSession::new(Path::new("")).id
        ));
        std::fs::create_dir(&root).unwrap();
        let first = DesktopSession::new(&root);
        assert!(first.startup_script().contains("__dnaDesktopClosed=null"));
        first.closed().unwrap();
        let crashed = DesktopSession::new(&root);
        assert_ne!(first.id, crashed.id);
        assert!(
            crashed
                .startup_script()
                .contains(&format!("__dnaDesktopClosed=\"{}\"", first.id))
        );
        let next = DesktopSession::new(&root);
        assert!(!next.startup_script().contains(&crashed.id));
        assert!(next.startup_script().contains(&first.id));
        std::fs::remove_file(first.path).unwrap();
        std::fs::remove_dir(root).unwrap();
    }
}
