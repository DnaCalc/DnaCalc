//! Mode 1 COM registration of DNA Calc (docs/architecture/API_FACES.md section 3.3, dc-aei0r):
//! the keys that let `CreateObject("DnaCalc.Application")` start `dna-calc-desktop` cold, written
//! per user under `HKCU\Software\Classes` and nowhere else.
//!
//! Only DNA Calc's own identity is written: the ProgID `DnaCalc.Application` and its version
//! ProgID, our CLSID with `LocalServer32`, and our own type library (own LIBID). No Excel key is
//! read, written or shadowed: [`owns`] is the one test every write and delete passes, and it
//! names exactly four roots. A manifest beside the type library records what was written;
//! [`unregister`] removes exactly those roots, the type library file and the manifest.
//!
//! The registry is behind [`Registry`]: [`HkcuClasses`] on Windows, an in-memory map in the
//! tests, so the key set, the refusals and the removal are tested on every platform.

use std::path::{Path, PathBuf};

/// The ProgID a client passes to `CreateObject`.
pub const PROG_ID: &str = "DnaCalc.Application";
/// The versioned ProgID.
pub const VERSION_PROG_ID: &str = "DnaCalc.Application.1";
/// DnaCalc.Application's class id (`calc_com_host::APPLICATION_CLSID`), independent of Excel's.
pub const CLSID: &str = "{B363DB86-B412-4C60-91F2-9D538F75BB65}";
/// The library id of DNA Calc's own type library.
pub const LIBID: &str = "{7C1E5A42-3D9B-4F60-A6B1-5E2D8C4F9A17}";
/// The type library's version.
pub const TYPELIB_VERSION: &str = "1.0";
/// The name of the manifest file written beside the type library.
pub const MANIFEST_FILE: &str = "registration.txt";
/// The name of the type library file.
pub const TYPELIB_FILE: &str = "DnaCalc.tlb";

/// The one registry area this module writes, relative to `HKEY_CURRENT_USER`.
pub const CLASSES: &str = "Software\\Classes";

/// What the registration code needs of a registry whose root is `HKCU\Software\Classes`. Key
/// paths are relative to that root, with backslash separators.
pub trait Registry {
    /// Creates `key` if need be and sets its value `name` (empty for the default value).
    fn set(&mut self, key: &str, name: &str, value: &str) -> Result<(), String>;
    /// The string value `name` of `key`.
    fn get(&self, key: &str, name: &str) -> Option<String>;
    /// Whether `key` exists.
    fn exists(&self, key: &str) -> bool;
    /// Deletes `key` and everything under it; a missing key is not an error.
    fn delete_tree(&mut self, key: &str) -> Result<(), String>;
}

/// The four key trees DNA Calc owns.
pub fn roots() -> [String; 4] {
    [
        PROG_ID.to_owned(),
        VERSION_PROG_ID.to_owned(),
        format!("CLSID\\{CLSID}"),
        format!("TypeLib\\{LIBID}"),
    ]
}

/// Whether `key` is inside one of DNA Calc's own roots (compared as Windows compares keys, ignoring case).
pub fn owns(key: &str) -> bool {
    let key = key.to_ascii_lowercase();
    roots().iter().any(|root| {
        let root = root.to_ascii_lowercase();
        key == root || key.starts_with(&format!("{root}\\"))
    })
}

/// One value to write.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// The key, relative to `HKCU\Software\Classes`.
    pub key: String,
    /// The value name; empty is the default value.
    pub name: &'static str,
    /// The string value.
    pub value: String,
}

fn entry(key: impl Into<String>, name: &'static str, value: impl Into<String>) -> Entry {
    Entry {
        key: key.into(),
        name,
        value: value.into(),
    }
}

/// Every value mode 1 writes for the executable `exe` and the type library file `tlb`.
pub fn plan(exe: &Path, tlb: &Path) -> Vec<Entry> {
    let clsid = format!("CLSID\\{CLSID}");
    let typelib = format!("TypeLib\\{LIBID}\\{TYPELIB_VERSION}");
    let folder = tlb.parent().map(|p| p.display().to_string()).unwrap_or_default();
    let mut entries = Vec::new();
    for (prog, with_current) in [(PROG_ID, true), (VERSION_PROG_ID, false)] {
        entries.push(entry(prog, "", "DNA Calc Application"));
        entries.push(entry(format!("{prog}\\CLSID"), "", CLSID));
        if with_current {
            entries.push(entry(format!("{prog}\\CurVer"), "", VERSION_PROG_ID));
        }
    }
    entries.push(entry(&clsid, "", "DNA Calc Application"));
    entries.push(entry(format!("{clsid}\\ProgID"), "", VERSION_PROG_ID));
    entries.push(entry(format!("{clsid}\\VersionIndependentProgID"), "", PROG_ID));
    entries.push(entry(
        format!("{clsid}\\LocalServer32"),
        "",
        format!("\"{}\"", exe.display()),
    ));
    entries.push(entry(format!("{clsid}\\Programmable"), "", ""));
    entries.push(entry(format!("{clsid}\\TypeLib"), "", LIBID));
    entries.push(entry(format!("{clsid}\\Version"), "", TYPELIB_VERSION));
    entries.push(entry(&typelib, "", "DNA Calc Object Library"));
    entries.push(entry(format!("{typelib}\\0\\win64"), "", tlb.display().to_string()));
    entries.push(entry(format!("{typelib}\\FLAGS"), "", "0"));
    entries.push(entry(format!("{typelib}\\HELPDIR"), "", folder));
    entries
}

/// What a registration recorded, and where.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Manifest {
    /// The executable the class starts.
    pub exe: PathBuf,
    /// The type library file written.
    pub tlb: PathBuf,
    /// The key roots written.
    pub roots: Vec<String>,
}

impl Manifest {
    fn text(&self) -> String {
        let mut text = String::from("dnacalc-com-registration 1\n");
        text.push_str(&format!("exe={}\ntlb={}\n", self.exe.display(), self.tlb.display()));
        for root in &self.roots {
            text.push_str(&format!("root={root}\n"));
        }
        text
    }

    /// Reads a manifest; `None` when the file is missing or is not one.
    pub fn load(path: &Path) -> Option<Manifest> {
        let text = std::fs::read_to_string(path).ok()?;
        let mut lines = text.lines();
        if lines.next()? != "dnacalc-com-registration 1" {
            return None;
        }
        let (mut exe, mut tlb, mut roots) = (None, None, Vec::new());
        for line in lines {
            match line.split_once('=') {
                Some(("exe", v)) => exe = Some(PathBuf::from(v)),
                Some(("tlb", v)) => tlb = Some(PathBuf::from(v)),
                Some(("root", v)) => roots.push(v.to_owned()),
                _ => {}
            }
        }
        Some(Manifest {
            exe: exe?,
            tlb: tlb?,
            roots,
        })
    }
}

/// Writes mode 1: refuses when a DNA Calc root exists that no manifest accounts for; otherwise
/// writes every entry of [`plan`], then the manifest. A failed write removes what this call wrote.
/// The type library file `tlb` is written by the caller before this is called.
pub fn register(
    registry: &mut dyn Registry,
    exe: &Path,
    tlb: &Path,
    manifest: &Path,
) -> Result<Manifest, String> {
    if Manifest::load(manifest).is_none() {
        if let Some(found) = roots().into_iter().find(|root| registry.exists(root)) {
            return Err(format!(
                "HKCU\\{CLASSES}\\{found} exists and no DNA Calc manifest accounts for it; \
                 run --unregister-com first (it removes only DNA Calc's own keys)"
            ));
        }
    }
    let written = Manifest {
        exe: exe.to_owned(),
        tlb: tlb.to_owned(),
        roots: roots().to_vec(),
    };
    let result = (|| {
        for item in plan(exe, tlb) {
            if !owns(&item.key) {
                return Err(format!("refusing to write outside DNA Calc's keys: {}", item.key));
            }
            registry.set(&item.key, item.name, &item.value)?;
        }
        if let Some(folder) = manifest.parent() {
            std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
        }
        std::fs::write(manifest, written.text()).map_err(|e| e.to_string())
    })();
    if let Err(why) = result {
        for root in roots() {
            let _ = registry.delete_tree(&root);
        }
        return Err(why);
    }
    Ok(written)
}

/// Removes mode 1: the four DNA Calc roots, the type library file the manifest names, and the
/// manifest. Returns the roots that existed and were removed. Nothing else is touched.
pub fn unregister(registry: &mut dyn Registry, manifest: &Path) -> Result<Vec<String>, String> {
    let mut removed = Vec::new();
    for root in roots() {
        if registry.exists(&root) {
            if !owns(&root) {
                return Err(format!("refusing to delete outside DNA Calc's keys: {root}"));
            }
            registry.delete_tree(&root)?;
            removed.push(root);
        }
    }
    if let Some(recorded) = Manifest::load(manifest) {
        match std::fs::remove_file(&recorded.tlb) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("{}: {e}", recorded.tlb.display())),
        }
    }
    match std::fs::remove_file(manifest) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(format!("{}: {e}", manifest.display())),
    }
    Ok(removed)
}

/// What `--com-status` reports: the mode and the evidence, as lines of text.
pub fn status(registry: &dyn Registry, manifest: &Path) -> (u8, Vec<String>) {
    let mut lines = Vec::new();
    let recorded = Manifest::load(manifest);
    let class = format!("CLSID\\{CLSID}");
    let server = registry.get(&format!("{class}\\LocalServer32"), "");
    let prog = registry.get(&format!("{PROG_ID}\\CLSID"), "");
    let registered = server.is_some() && prog.as_deref() == Some(CLSID);
    lines.push(format!(
        "mode: {}",
        if registered {
            "1 (own identity, per user)"
        } else {
            "0 (none: a running DNA Calc publishes itself in the Running Object Table)"
        }
    ));
    lines.push(format!("ProgID {PROG_ID}: {}", prog.as_deref().unwrap_or("not registered")));
    lines.push(format!("CLSID {CLSID}: {}", server.as_deref().unwrap_or("no LocalServer32")));
    let tlb = registry.get(&format!("TypeLib\\{LIBID}\\{TYPELIB_VERSION}\\0\\win64"), "");
    lines.push(format!("type library {LIBID}: {}", tlb.as_deref().unwrap_or("not registered")));
    if let Some(path) = &tlb {
        lines.push(format!("type library file present: {}", Path::new(path).exists()));
    }
    if let Some(server) = &server {
        let exe = server.trim_matches('"');
        lines.push(format!("server executable present: {}", Path::new(exe).exists()));
    }
    lines.push(match recorded {
        Some(m) => format!("manifest {}: {} roots, exe {}", manifest.display(), m.roots.len(), m.exe.display()),
        None => format!("manifest {}: none", manifest.display()),
    });
    lines.push("mode 2 (Excel-compatible): not available; DNA Calc writes no Excel key".to_owned());
    (u8::from(registered), lines)
}

/// The folder holding the manifest and the type library: `<settings folder>\com`.
pub fn folder(settings: &Path) -> PathBuf {
    settings.join("com")
}

/// `HKCU\Software\Classes` through the Win32 registry API.
#[cfg(windows)]
pub struct HkcuClasses;

#[cfg(windows)]
mod windows_registry {
    use super::{CLASSES, HkcuClasses, Registry, owns};
    use windows_sys::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_OPTION_NON_VOLATILE, REG_SZ, RegCloseKey,
        RegCreateKeyExW, RegDeleteTreeW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
    };

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(Some(0)).collect()
    }
    fn path(key: &str) -> Vec<u16> {
        wide(&format!("{CLASSES}\\{key}"))
    }
    fn check(code: u32, what: &str) -> Result<(), String> {
        if code == 0 {
            Ok(())
        } else {
            Err(format!("{what}: Win32 error {code}"))
        }
    }

    impl Registry for HkcuClasses {
        fn set(&mut self, key: &str, name: &str, value: &str) -> Result<(), String> {
            if !owns(key) {
                return Err(format!("refusing to write outside DNA Calc's keys: {key}"));
            }
            let mut handle: HKEY = std::ptr::null_mut();
            let code = unsafe {
                RegCreateKeyExW(
                    HKEY_CURRENT_USER,
                    path(key).as_ptr(),
                    0,
                    std::ptr::null(),
                    REG_OPTION_NON_VOLATILE,
                    KEY_WRITE,
                    std::ptr::null(),
                    &mut handle,
                    std::ptr::null_mut(),
                )
            };
            check(code, &format!("create HKCU\\{CLASSES}\\{key}"))?;
            let data = wide(value);
            let name = wide(name);
            let code = unsafe {
                RegSetValueExW(
                    handle,
                    name.as_ptr(),
                    0,
                    REG_SZ,
                    data.as_ptr().cast(),
                    (data.len() * 2) as u32,
                )
            };
            unsafe { RegCloseKey(handle) };
            check(code, &format!("set HKCU\\{CLASSES}\\{key}"))
        }

        fn get(&self, key: &str, name: &str) -> Option<String> {
            let mut handle: HKEY = std::ptr::null_mut();
            let code = unsafe {
                RegOpenKeyExW(HKEY_CURRENT_USER, path(key).as_ptr(), 0, KEY_READ, &mut handle)
            };
            if code != 0 {
                return None;
            }
            let name = wide(name);
            let mut size = 0u32;
            let mut kind = 0u32;
            let code = unsafe {
                RegQueryValueExW(
                    handle,
                    name.as_ptr(),
                    std::ptr::null(),
                    &mut kind,
                    std::ptr::null_mut(),
                    &mut size,
                )
            };
            let mut text = None;
            if code == 0 && kind == REG_SZ {
                let mut buffer = vec![0u16; (size as usize).div_ceil(2)];
                let code = unsafe {
                    RegQueryValueExW(
                        handle,
                        name.as_ptr(),
                        std::ptr::null(),
                        &mut kind,
                        buffer.as_mut_ptr().cast(),
                        &mut size,
                    )
                };
                if code == 0 {
                    let length = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
                    text = Some(String::from_utf16_lossy(&buffer[..length]));
                }
            }
            unsafe { RegCloseKey(handle) };
            text
        }

        fn exists(&self, key: &str) -> bool {
            let mut handle: HKEY = std::ptr::null_mut();
            let code = unsafe {
                RegOpenKeyExW(HKEY_CURRENT_USER, path(key).as_ptr(), 0, KEY_READ, &mut handle)
            };
            if code == 0 {
                unsafe { RegCloseKey(handle) };
            }
            code == 0
        }

        fn delete_tree(&mut self, key: &str) -> Result<(), String> {
            if !owns(key) {
                return Err(format!("refusing to delete outside DNA Calc's keys: {key}"));
            }
            const NOT_FOUND: u32 = 2;
            let code = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, path(key).as_ptr()) };
            if code == 0 || code == NOT_FOUND {
                Ok(())
            } else {
                Err(format!("delete HKCU\\{CLASSES}\\{key}: Win32 error {code}"))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[derive(Default)]
    struct Memory {
        keys: BTreeMap<String, BTreeMap<String, String>>,
        /// Keys that belong to someone else (Excel's), which must never change.
        outside: BTreeMap<String, BTreeMap<String, String>>,
        fail_after: Option<usize>,
        writes: usize,
    }
    impl Registry for Memory {
        fn set(&mut self, key: &str, name: &str, value: &str) -> Result<(), String> {
            if self.fail_after.is_some_and(|n| self.writes >= n) {
                return Err("injected failure".into());
            }
            self.writes += 1;
            let target = if owns(key) { &mut self.keys } else { &mut self.outside };
            target.entry(key.to_owned()).or_default().insert(name.to_owned(), value.to_owned());
            Ok(())
        }
        fn get(&self, key: &str, name: &str) -> Option<String> {
            self.keys.get(key)?.get(name).cloned()
        }
        fn exists(&self, key: &str) -> bool {
            self.keys.keys().chain(self.outside.keys()).any(|k| {
                k.eq_ignore_ascii_case(key)
                    || k.to_ascii_lowercase().starts_with(&format!("{}\\", key.to_ascii_lowercase()))
            })
        }
        fn delete_tree(&mut self, key: &str) -> Result<(), String> {
            assert!(owns(key), "deleted outside DNA Calc's keys: {key}");
            self.keys.retain(|k, _| !(k == key || k.starts_with(&format!("{key}\\"))));
            Ok(())
        }
    }

    fn scratch(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("dnacalc-com-registration-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }
    fn excel() -> BTreeMap<String, BTreeMap<String, String>> {
        let mut keys = BTreeMap::new();
        for key in [
            "Excel.Application",
            "CLSID\\{00024500-0000-0000-C000-000000000046}",
            "CLSID\\{00024500-0000-0000-C000-000000000046}\\LocalServer32",
            "TypeLib\\{00020813-0000-0000-C000-000000000046}",
            "Interface\\{000208D5-0000-0000-C000-000000000046}",
        ] {
            keys.insert(key.to_owned(), BTreeMap::from([(String::new(), "Microsoft Excel".to_owned())]));
        }
        keys
    }

    /// Native-only: a native-only crate. The plan writes only inside DNA Calc's four roots and names no Excel key.
    #[test]
    fn the_plan_stays_inside_dna_calcs_roots() {
        let entries = plan(Path::new("C:\\App\\dna-calc-desktop.exe"), Path::new("C:\\Data\\com\\DnaCalc.tlb"));
        assert!(entries.len() >= 15);
        for e in &entries {
            assert!(owns(&e.key), "{}", e.key);
            assert!(!e.key.to_ascii_lowercase().contains("excel"), "{}", e.key);
            assert!(!e.key.contains("00024500"), "{}", e.key);
        }
        let server = entries.iter().find(|e| e.key.ends_with("LocalServer32")).unwrap();
        assert_eq!(server.value, "\"C:\\App\\dna-calc-desktop.exe\"");
        assert!(owns("dnacalc.application\\clsid") && !owns("Excel.Application") && !owns("DnaCalc.ApplicationX"));
        assert!(!owns("CLSID\\{00024500-0000-0000-C000-000000000046}"));
    }

    /// Native-only: it writes the manifest and type library files. Register, status, unregister: the keys appear and disappear, Excel's never change, the
    /// type library file and the manifest go.
    #[test]
    fn register_then_unregister_leaves_no_key_and_excel_untouched() {
        let folder = scratch("round");
        let (tlb, manifest) = (folder.join(TYPELIB_FILE), folder.join(MANIFEST_FILE));
        std::fs::write(&tlb, b"tlb").unwrap();
        let mut registry = Memory { outside: excel(), ..Default::default() };
        let before = (registry.outside.clone(), registry.keys.clone());
        assert_eq!(before.1.len(), 0);
        assert_eq!(status(&registry, &manifest).0, 0);

        let exe = Path::new("C:\\App\\dna-calc-desktop.exe");
        let written = register(&mut registry, exe, &tlb, &manifest).unwrap();
        assert_eq!(written.roots.len(), 4);
        assert_eq!(Manifest::load(&manifest), Some(written));
        let (mode, lines) = status(&registry, &manifest);
        assert_eq!(mode, 1, "{lines:?}");
        assert_eq!(registry.get("DnaCalc.Application\\CLSID", ""), Some(CLSID.to_owned()));
        assert_eq!(registry.outside, before.0, "Excel's keys are unchanged");
        // Registering again with a manifest present rewrites in place.
        register(&mut registry, exe, &tlb, &manifest).unwrap();

        let removed = unregister(&mut registry, &manifest).unwrap();
        assert_eq!(removed.len(), 4);
        assert!(registry.keys.is_empty(), "{:?}", registry.keys.keys());
        assert_eq!(registry.outside, before.0);
        assert!(!tlb.exists() && !manifest.exists());
        assert_eq!(status(&registry, &manifest).0, 0);
        // Unregistering nothing is not an error.
        assert!(unregister(&mut registry, &manifest).unwrap().is_empty());
        let _ = std::fs::remove_dir_all(folder);
    }

    /// Native-only: it uses the file system. A DNA Calc key that no manifest accounts for is not overwritten silently.
    #[test]
    fn a_key_without_a_manifest_is_refused() {
        let folder = scratch("refuse");
        let manifest = folder.join(MANIFEST_FILE);
        let mut registry = Memory::default();
        registry.set(PROG_ID, "", "someone else's").unwrap();
        let error = register(&mut registry, Path::new("C:\\a.exe"), &folder.join("t.tlb"), &manifest).unwrap_err();
        assert!(error.contains("--unregister-com"), "{error}");
        assert_eq!(registry.get(PROG_ID, ""), Some("someone else's".to_owned()));
        let _ = std::fs::remove_dir_all(folder);
    }

    /// Native-only: it uses the file system. A write that fails part way removes what the call wrote.
    #[test]
    fn a_failed_registration_rolls_back() {
        let folder = scratch("rollback");
        let manifest = folder.join(MANIFEST_FILE);
        let mut registry = Memory { fail_after: Some(7), ..Default::default() };
        let error = register(&mut registry, Path::new("C:\\a.exe"), &folder.join("t.tlb"), &manifest).unwrap_err();
        assert_eq!(error, "injected failure");
        assert!(registry.keys.is_empty());
        assert!(!manifest.exists());
        let _ = std::fs::remove_dir_all(folder);
    }
}
