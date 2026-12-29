//! COM registration of DNA Calc (docs/architecture/API_FACES.md section 3.3, dc-aei0r): the keys that let
//! `CreateObject("DnaCalc.Application")` make an application, written per user under `HKCU\Software\Classes`
//! and nowhere else. The class has two servers: `dna-calc-desktop`, started as a program of its own
//! ([`register`]), and `dnacalc.dll`, loaded into the client ([`register_library`], dc-nqe35). Each can be
//! registered and withdrawn without the other. Where both are, COM gives a client the one in its own process,
//! unless the client asks for a local server.
//!
//! Only DNA Calc's own identity is written: the ProgID `DnaCalc.Application` and its version ProgID, our CLSID
//! and our own type library (own LIBID). No Excel key is read, written or shadowed: [`owns`] is the one test
//! every write and delete passes, and it names exactly four roots. For the program a manifest beside the type
//! library records what was written.
//!
//! The registry is behind [`Registry`]: [`HkcuClasses`] on Windows, an in-memory map in the tests, so the key
//! set, the refusals and the removal are tested on every platform. A CLSID has separate keys for 64-bit and
//! 32-bit clients, and the other roots are one for both.

use std::path::{Path, PathBuf};

/// The ProgID a client passes to `CreateObject`.
pub const PROG_ID: &str = calc_identity::THIS.com.prog_id;
/// The versioned ProgID.
pub const VERSION_PROG_ID: &str = calc_identity::THIS.com.version_prog_id;
/// DnaCalc.Application's class id (`calc_com_host::APPLICATION_CLSID`), independent of Excel's.
pub const CLSID: &str = calc_identity::THIS.com.clsid;
/// The library id of DNA Calc's own type library.
pub const LIBID: &str = calc_identity::THIS.com.libid;
/// The type library's version.
pub const TYPELIB_VERSION: &str = "1.0";
/// The name of the manifest file written beside the type library.
pub const MANIFEST_FILE: &str = "registration.txt";
/// The name of the type library file.
pub const TYPELIB_FILE: &str = if cfg!(target_pointer_width = "32") { "DnaCalc32.tlb" } else { "DnaCalc.tlb" };
/// The key of the class that names the program.
const PROGRAM: &str = "LocalServer32";
/// The key of the class that names the library.
const LIBRARY: &str = "InprocServer32";
/// The key of the type library that names its file for this process's kind of client.
const TYPELIB_FOR: &str = if cfg!(target_pointer_width = "32") { "win32" } else { "win64" };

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

/// Every value that registers `server`, a key of the class with its default value, with the type library file `tlb`.
fn plan(server: &str, value: String, tlb: &Path) -> Vec<Entry> {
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
    entries.push(entry(format!("{clsid}\\{server}"), "", value));
    if server == LIBRARY {
        entries.push(entry(format!("{clsid}\\{server}"), "ThreadingModel", "Apartment"));
    }
    entries.push(entry(format!("{clsid}\\Programmable"), "", ""));
    entries.push(entry(format!("{clsid}\\TypeLib"), "", LIBID));
    entries.push(entry(format!("{clsid}\\Version"), "", TYPELIB_VERSION));
    entries.push(entry(&typelib, "", "DNA Calc Object Library"));
    entries.push(entry(format!("{typelib}\\0\\{TYPELIB_FOR}"), "", tlb.display().to_string()));
    entries.push(entry(format!("{typelib}\\FLAGS"), "", "0"));
    entries.push(entry(format!("{typelib}\\HELPDIR"), "", folder));
    entries
}

fn write(registry: &mut dyn Registry, entries: &[Entry]) -> Result<(), String> {
    for item in entries {
        if !owns(&item.key) {
            return Err(format!("refusing to write outside DNA Calc's keys: {}", item.key));
        }
        registry.set(&item.key, item.name, &item.value)?;
    }
    Ok(())
}

/// Take back `server`, and every key that no server needs then. `other` holds the class of the clients of the
/// other bitness. Answers the keys that existed and were removed, and whether the type library file is still named.
fn withdraw(registry: &mut dyn Registry, other: &dyn Registry, server: &str) -> Result<(Vec<String>, bool), String> {
    let class = format!("CLSID\\{CLSID}");
    let serves = |registry: &dyn Registry| {
        [PROGRAM, LIBRARY].iter().any(|server| registry.exists(&format!("{class}\\{server}")))
    };
    let mut removed = Vec::new();
    let mut remove = |registry: &mut dyn Registry, key: String| {
        if registry.exists(&key) {
            registry.delete_tree(&key)?;
            removed.push(key);
        }
        Ok::<(), String>(())
    };
    let own = format!("{class}\\{server}");
    if registry.exists(&own) {
        registry.delete_tree(&own)?;
        if serves(registry) {
            return Ok((vec![own], true));
        }
    } else if serves(registry) {
        return Ok((vec![], true));
    }
    if serves(other) {
        remove(registry, class)?;
        remove(registry, format!("TypeLib\\{LIBID}\\{TYPELIB_VERSION}\\0\\{TYPELIB_FOR}"))?;
    } else {
        for root in roots() {
            remove(registry, root)?;
        }
    }
    Ok((removed, false))
}

/// Registers `dll`, this library, as the class's server in the client's own process. The type library file `tlb`
/// is written by the caller before this is called.
pub fn register_library(
    registry: &mut dyn Registry,
    other: &dyn Registry,
    dll: &Path,
    tlb: &Path,
) -> Result<(), String> {
    if registry.exists(PROG_ID) && registry.get(&format!("{PROG_ID}\\CLSID"), "").as_deref() != Some(CLSID) {
        return Err(format!("HKCU\\{CLASSES}\\{PROG_ID} exists and is not DNA Calc's"));
    }
    write(registry, &plan(LIBRARY, dll.display().to_string(), tlb)).inspect_err(|_| {
        let _ = withdraw(registry, other, LIBRARY);
    })
}

/// Takes back what [`register_library`] wrote. The type library file `tlb` goes with the last server that names it.
pub fn unregister_library(registry: &mut dyn Registry, other: &dyn Registry, tlb: &Path) -> Result<Vec<String>, String> {
    let (removed, kept) = withdraw(registry, other, LIBRARY)?;
    if !kept {
        remove_file(tlb)?;
    }
    Ok(removed)
}

fn remove_file(path: &Path) -> Result<(), String> {
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(format!("{}: {e}", path.display())),
        _ => Ok(()),
    }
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

/// Registers the program `exe`: refuses when a DNA Calc root exists that neither a manifest nor the library
/// accounts for; otherwise writes every entry of the plan, then the manifest. A failed write takes back what this
/// call wrote. The type library file `tlb` is written by the caller before this is called.
pub fn register(
    registry: &mut dyn Registry,
    other: &dyn Registry,
    exe: &Path,
    tlb: &Path,
    manifest: &Path,
) -> Result<Manifest, String> {
    let library = format!("CLSID\\{CLSID}\\{LIBRARY}");
    if Manifest::load(manifest).is_none() && !registry.exists(&library) && !other.exists(&library) {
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
        write(registry, &plan(PROGRAM, format!("\"{}\"", exe.display()), tlb))?;
        if let Some(folder) = manifest.parent() {
            std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
        }
        std::fs::write(manifest, written.text()).map_err(|e| e.to_string())
    })();
    if let Err(why) = result {
        let _ = withdraw(registry, other, PROGRAM);
        return Err(why);
    }
    Ok(written)
}

/// Takes back the program's registration, with the type library file the manifest names unless the library still
/// needs it, and the manifest. Answers the keys that existed and were removed. Nothing else is touched.
pub fn unregister(registry: &mut dyn Registry, other: &dyn Registry, manifest: &Path) -> Result<Vec<String>, String> {
    let (removed, kept) = withdraw(registry, other, PROGRAM)?;
    if let Some(recorded) = Manifest::load(manifest)
        && !kept
    {
        remove_file(&recorded.tlb)?;
    }
    remove_file(manifest)?;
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
    if let Some(library) = registry.get(&format!("{class}\\{LIBRARY}"), "") {
        lines.push(format!("in the client's own process: {library}"));
    }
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

/// `HKCU\Software\Classes` through the Win32 registry API, as clients of one bitness see it.
#[cfg(windows)]
pub struct HkcuClasses(windows::Win32::System::Registry::REG_SAM_FLAGS);

#[cfg(windows)]
mod windows_registry {
    use super::{CLASSES, HkcuClasses, Registry, owns};
    use windows::{
        Win32::{
            Foundation::{ERROR_FILE_NOT_FOUND, WIN32_ERROR},
            System::Registry::{
                HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_WOW64_32KEY, KEY_WOW64_64KEY, KEY_WRITE, REG_OPTION_NON_VOLATILE,
                REG_SAM_FLAGS, REG_SZ, RegCloseKey, RegCreateKeyExW, RegDeleteTreeW, RegOpenKeyExW, RegQueryValueExW,
                RegSetValueExW,
            },
        },
        core::HSTRING,
    };

    fn path(key: &str) -> HSTRING {
        format!("{CLASSES}\\{key}").into()
    }
    fn check(code: WIN32_ERROR, what: &str) -> Result<(), String> {
        code.ok().map_err(|why| format!("{what}: {why}"))
    }

    struct Key(HKEY);
    impl Drop for Key {
        fn drop(&mut self) {
            let _ = unsafe { RegCloseKey(self.0) };
        }
    }

    impl HkcuClasses {
        /// What clients of this process's bitness see.
        pub const OWN: Self = Self(REG_SAM_FLAGS(0));
        /// What clients of the other bitness see. It is only read.
        pub const OTHER: Self =
            Self(if cfg!(target_pointer_width = "32") { KEY_WOW64_64KEY } else { KEY_WOW64_32KEY });

        fn open(&self, key: &str) -> Option<Key> {
            let mut handle = HKEY::default();
            let code = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, &path(key), None, KEY_READ | self.0, &mut handle) };
            code.is_ok().then_some(Key(handle))
        }
    }

    impl Registry for HkcuClasses {
        fn set(&mut self, key: &str, name: &str, value: &str) -> Result<(), String> {
            if !owns(key) {
                return Err(format!("refusing to write outside DNA Calc's keys: {key}"));
            }
            let mut handle = HKEY::default();
            let code = unsafe {
                RegCreateKeyExW(
                    HKEY_CURRENT_USER,
                    &path(key),
                    None,
                    None,
                    REG_OPTION_NON_VOLATILE,
                    KEY_WRITE | self.0,
                    None,
                    &mut handle,
                    None,
                )
            };
            check(code, &format!("create HKCU\\{CLASSES}\\{key}"))?;
            let handle = Key(handle);
            let data: Vec<u8> = value.encode_utf16().chain(Some(0)).flat_map(u16::to_le_bytes).collect();
            let code = unsafe { RegSetValueExW(handle.0, &HSTRING::from(name), None, REG_SZ, Some(&data)) };
            check(code, &format!("set HKCU\\{CLASSES}\\{key}"))
        }

        fn get(&self, key: &str, name: &str) -> Option<String> {
            let handle = self.open(key)?;
            let name = HSTRING::from(name);
            let (mut kind, mut size) = (Default::default(), 0u32);
            let code = unsafe { RegQueryValueExW(handle.0, &name, None, Some(&mut kind), None, Some(&mut size)) };
            if code.is_err() || kind != REG_SZ {
                return None;
            }
            let mut buffer = vec![0u16; (size as usize).div_ceil(2)];
            let to = buffer.as_mut_ptr().cast();
            let code = unsafe { RegQueryValueExW(handle.0, &name, None, None, Some(to), Some(&mut size)) };
            let length = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
            code.is_ok().then(|| String::from_utf16_lossy(&buffer[..length]))
        }

        fn exists(&self, key: &str) -> bool {
            self.open(key).is_some()
        }

        fn delete_tree(&mut self, key: &str) -> Result<(), String> {
            if !owns(key) {
                return Err(format!("refusing to delete outside DNA Calc's keys: {key}"));
            }
            match unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &path(key)) } {
                ERROR_FILE_NOT_FOUND => Ok(()),
                code => check(code, &format!("delete HKCU\\{CLASSES}\\{key}")),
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
        let tlb = Path::new("C:\\Data\\com\\DnaCalc.tlb");
        let mut entries = plan(PROGRAM, "\"C:\\App\\dna-calc-desktop.exe\"".into(), tlb);
        entries.extend(plan(LIBRARY, "C:\\Lib\\dnacalc.dll".into(), tlb));
        assert!(entries.len() >= 15);
        for e in &entries {
            assert!(owns(&e.key), "{}", e.key);
            assert!(!e.key.to_ascii_lowercase().contains("excel"), "{}", e.key);
            assert!(!e.key.contains("00024500"), "{}", e.key);
        }
        let server = entries.iter().find(|e| e.key.ends_with("LocalServer32")).unwrap();
        assert_eq!(server.value, "\"C:\\App\\dna-calc-desktop.exe\"");
        assert!(owns(&format!("{}\\clsid", PROG_ID.to_lowercase())) && !owns("Excel.Application") && !owns(&format!("{PROG_ID}X")));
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
        let written = register(&mut registry, &Memory::default(), exe, &tlb, &manifest).unwrap();
        assert_eq!(written.roots.len(), 4);
        assert_eq!(Manifest::load(&manifest), Some(written));
        let (mode, lines) = status(&registry, &manifest);
        assert_eq!(mode, 1, "{lines:?}");
        assert_eq!(registry.get(&format!("{PROG_ID}\\CLSID"), ""), Some(CLSID.to_owned()));
        assert_eq!(registry.outside, before.0, "Excel's keys are unchanged");
        // Registering again with a manifest present rewrites in place.
        register(&mut registry, &Memory::default(), exe, &tlb, &manifest).unwrap();

        let removed = unregister(&mut registry, &Memory::default(), &manifest).unwrap();
        assert_eq!(removed.len(), 4);
        assert!(registry.keys.is_empty(), "{:?}", registry.keys.keys());
        assert_eq!(registry.outside, before.0);
        assert!(!tlb.exists() && !manifest.exists());
        assert_eq!(status(&registry, &manifest).0, 0);
        // Unregistering nothing is not an error.
        assert!(unregister(&mut registry, &Memory::default(), &manifest).unwrap().is_empty());
        let _ = std::fs::remove_dir_all(folder);
    }

    /// Native-only: it uses the file system. A DNA Calc key that no manifest accounts for is not overwritten silently.
    #[test]
    fn a_key_without_a_manifest_is_refused() {
        let folder = scratch("refuse");
        let manifest = folder.join(MANIFEST_FILE);
        let mut registry = Memory::default();
        registry.set(PROG_ID, "", "someone else's").unwrap();
        let error = register(&mut registry, &Memory::default(), Path::new("C:\\a.exe"), &folder.join("t.tlb"), &manifest).unwrap_err();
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
        let error = register(&mut registry, &Memory::default(), Path::new("C:\\a.exe"), &folder.join("t.tlb"), &manifest).unwrap_err();
        assert_eq!(error, "injected failure");
        assert!(registry.keys.is_empty());
        assert!(!manifest.exists());
        let _ = std::fs::remove_dir_all(folder);
    }

    /// Native-only: it uses the file system. The program and the library are registered beside each other, for
    /// clients of either bitness, and each leaves what the others need.
    #[test]
    fn the_library_and_the_program_are_independent() {
        let folder = scratch("library");
        let (tlb, manifest) = (folder.join(TYPELIB_FILE), folder.join(MANIFEST_FILE));
        let (exe, dll) = (Path::new("C:\\a.exe"), Path::new("C:\\b\\dnacalc.dll"));
        let class = format!("CLSID\\{CLSID}");
        let none = Memory::default();
        std::fs::write(&tlb, b"tlb").unwrap();
        let mut registry = Memory { outside: excel(), ..Default::default() };
        register_library(&mut registry, &none, dll, &tlb).unwrap();
        assert_eq!(registry.get(&format!("{class}\\InprocServer32"), ""), Some("C:\\b\\dnacalc.dll".into()));
        assert_eq!(registry.get(&format!("{class}\\InprocServer32"), "ThreadingModel"), Some("Apartment".into()));
        assert_eq!(status(&registry, &manifest).0, 0, "the program is not registered");

        register(&mut registry, &none, exe, &tlb, &manifest).unwrap();
        assert_eq!(unregister_library(&mut registry, &none, &tlb).unwrap(), [format!("{class}\\InprocServer32")]);
        assert!(tlb.exists() && status(&registry, &manifest).0 == 1);
        register_library(&mut registry, &none, dll, &tlb).unwrap();
        assert_eq!(unregister(&mut registry, &none, &manifest).unwrap(), [format!("{class}\\LocalServer32")]);
        assert!(tlb.exists() && !manifest.exists());

        // A library for the other clients keeps the ProgID, and goes last.
        let mut other = Memory::default();
        register_library(&mut other, &none, dll, &tlb).unwrap();
        unregister_library(&mut registry, &other, &tlb).unwrap();
        assert!(registry.exists(PROG_ID) && !registry.exists(&class) && !tlb.exists());
        unregister_library(&mut registry, &none, &tlb).unwrap();
        assert!(registry.keys.is_empty(), "{:?}", registry.keys.keys());
        assert_eq!(registry.outside, excel(), "Excel's keys are unchanged");

        registry.set(&format!("{PROG_ID}\\CLSID"), "", "{0}").unwrap();
        assert!(register_library(&mut registry, &none, dll, &tlb).is_err());
        let _ = std::fs::remove_dir_all(folder);
    }
}
