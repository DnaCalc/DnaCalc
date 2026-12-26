//! Where a person's settings and the page's own data are kept, by each system's custom.
use std::path::PathBuf;

fn named(name: &str) -> Option<PathBuf> {
    std::env::var_os(name).filter(|value| !value.is_empty()).map(PathBuf::from)
}

/// The person's settings: `%LOCALAPPDATA%\DnaCalc`, `~/Library/Application Support/DNA Calc` on a Mac, else
/// `$XDG_CONFIG_HOME/dnacalc` (`~/.config/dnacalc`), beside the runner's `mounts.toml`. A person without such a
/// folder gets one under the temporary folder.
pub fn settings() -> PathBuf {
    let folder = if cfg!(windows) {
        named("LOCALAPPDATA").map(|base| base.join("DnaCalc"))
    } else if cfg!(target_os = "macos") {
        named("HOME").map(|home| home.join("Library/Application Support/DNA Calc"))
    } else {
        named("XDG_CONFIG_HOME").or_else(|| named("HOME").map(|home| home.join(".config"))).map(|base| base.join("dnacalc"))
    };
    folder.unwrap_or_else(|| std::env::temp_dir().join("DnaCalc"))
}

/// Where newer versions of the program are prepared, beside the page's data: `%LOCALAPPDATA%\DNA Calc\updates`,
/// `$XDG_DATA_HOME/dnacalc/updates` (`~/.local/share/dnacalc/updates`).
pub fn updates() -> PathBuf {
    page_data().with_file_name("updates")
}

/// The browser profile of DNA Calc's window: what `DNACALC_WEBVIEW2_DATA` names, else
/// `%LOCALAPPDATA%\DNA Calc\webview2`, `webview` beside a Mac's settings, else `$XDG_DATA_HOME/dnacalc/webview`
/// (`~/.local/share/dnacalc/webview`).
pub fn page_data() -> PathBuf {
    let folder = if cfg!(windows) {
        named("LOCALAPPDATA").map(|base| base.join("DNA Calc").join("webview2"))
    } else if cfg!(target_os = "macos") {
        named("HOME").map(|_| settings().join("webview"))
    } else {
        named("XDG_DATA_HOME").or_else(|| named("HOME").map(|home| home.join(".local/share"))).map(|base| base.join("dnacalc/webview"))
    };
    named("DNACALC_WEBVIEW2_DATA").or(folder).unwrap_or_else(|| std::env::temp_dir().join("dnacalc-webview2"))
}
