//! The per-user macro security level, stored (dc-15dk). One small text file,
//! `macro-security.txt`, holds the level's key; both desktop applications read and write the same
//! one in the per-user settings folder (folders.rs, or the folder
//! `DNACALC_SETTINGS_DIR` names), so the level is one choice for the person, as Excel's trust
//! centre is. A missing or damaged file is the default, Off.
//!
//! `--trust-macros` and `DNACALC_TRUST_ALL_MACROS=1` pin a level over the stored level
//! ([`calc_macro_security::MacroPolicy::resolve`]); a pinned level is never written here.

use calc_macro_security::{MacroPolicy, MacroSecurity, TRUST_ENV};
use std::path::{Path, PathBuf};

/// The environment variable that names the settings folder (scripts and tests).
pub const FOLDER_ENV: &str = "DNACALC_SETTINGS_DIR";

const FILE: &str = "macro-security.txt";

/// The per-user settings folder: `DNACALC_SETTINGS_DIR`, else [`crate::folders::settings`].
pub fn default_folder() -> PathBuf {
    std::env::var_os(FOLDER_ENV).filter(|v| !v.is_empty()).map_or_else(crate::folders::settings, PathBuf::from)
}

/// The stored level in `folder`; none yet, or a file that does not name a level, is Off.
pub fn load(folder: &Path) -> MacroSecurity {
    std::fs::read_to_string(folder.join(FILE))
        .ok()
        .and_then(|text| MacroSecurity::parse(&text))
        .unwrap_or_default()
}

/// Stores the level in `folder`.
pub fn save(folder: &Path, level: MacroSecurity) -> std::io::Result<()> {
    std::fs::create_dir_all(folder)?;
    std::fs::write(folder.join(FILE), format!("{}\n", level.key()))
}

const CODE_FILE: &str = "macro-code-access.txt";

/// Whether the person lets macros and add-ins read and change macro code: Excel's "Trust access to the VBA project object
/// model" (dc-oxh8w.41). None stored yet is no.
pub fn code_access(folder: &Path) -> bool {
    std::fs::read_to_string(folder.join(CODE_FILE)).is_ok_and(|text| text.trim() == "allowed")
}

/// Stores that choice in `folder`.
pub fn save_code_access(folder: &Path, allowed: bool) -> std::io::Result<()> {
    std::fs::create_dir_all(folder)?;
    std::fs::write(folder.join(CODE_FILE), if allowed { "allowed\n" } else { "off\n" })
}

/// The level in force at start-up: the stored one, or the level pinned by `--trust-macros`
/// (`flag`) or `DNACALC_TRUST_ALL_MACROS=1` (Unguarded), or by `--macros LEVEL` (`option`).
pub fn policy(folder: &Path, flag: bool, option: Option<MacroSecurity>) -> MacroPolicy {
    MacroPolicy::resolve(
        load(folder),
        flag,
        std::env::var(TRUST_ENV).ok().as_deref(),
        option,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let folder =
            std::env::temp_dir().join(format!("macro-security-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        folder
    }

    /// Native-only: it writes the per-user file. Each level survives a restart (a second read),
    /// and a first run, an empty file and a damaged one are Off.
    #[test]
    fn the_level_persists_per_user_and_defaults_to_ask() {
        let folder = folder("persist");
        assert_eq!(load(&folder), MacroSecurity::Off);
        for level in MacroSecurity::ALL {
            save(&folder, level).unwrap();
            assert_eq!(load(&folder), level);
        }
        std::fs::write(folder.join(FILE), "").unwrap();
        assert_eq!(load(&folder), MacroSecurity::Off);
        std::fs::write(folder.join(FILE), "\u{0}garbage").unwrap();
        assert_eq!(load(&folder), MacroSecurity::Off);
        let _ = std::fs::remove_dir_all(&folder);
    }

    /// Native-only: it writes the per-user file.
    #[test]
    fn macro_code_is_closed_until_the_person_opens_it() {
        let folder = folder("code");
        assert!(!code_access(&folder));
        for allowed in [true, false] {
            save_code_access(&folder, allowed).unwrap();
            assert_eq!(code_access(&folder), allowed);
        }
        let _ = std::fs::remove_dir_all(&folder);
    }

    /// Native-only: an old stored "safe" reads as Guarded, and saving Guarded writes "guarded"
    /// (dc-8ovd).
    #[test]
    fn old_stored_safe_reads_as_guarded_and_saves_as_guarded() {
        let folder = folder("legacy-safe");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join(FILE), "safe\n").unwrap();
        assert_eq!(load(&folder), MacroSecurity::Guarded);
        save(&folder, MacroSecurity::Guarded).unwrap();
        assert_eq!(
            std::fs::read_to_string(folder.join(FILE)).unwrap(),
            "guarded\n"
        );
        assert_eq!(load(&folder), MacroSecurity::Guarded);
        let _ = std::fs::remove_dir_all(&folder);
    }

    /// Native-only: it writes the per-user file. The flag pins Unguarded over a stored level and
    /// leaves the stored level as it was.
    #[test]
    fn the_flag_pins_enable_all_without_touching_the_stored_level() {
        let folder = folder("flag");
        save(&folder, MacroSecurity::Guarded).unwrap();
        let pinned = policy(&folder, true, None);
        assert_eq!(pinned.level(), MacroSecurity::Unguarded);
        assert!(pinned.pinned().is_some());
        assert_eq!(load(&folder), MacroSecurity::Guarded);
        let _ = std::fs::remove_dir_all(&folder);
    }
}
