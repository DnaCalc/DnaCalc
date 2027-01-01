//! Which .NET an add-in gets: a .NET that is installed only for this person counts too.
//!
//! An add-in made for .NET 6 or later (Excel-DNA's, or a COM add-in with a `.comhost.dll`) asks Microsoft's nethost for
//! `hostfxr.dll`, and .NET then takes every version from the folder that library lies in. nethost looks in one folder only:
//! the one in `DOTNET_ROOT_X64` or `DOTNET_ROOT`, else the one that the installer for the whole PC wrote into the registry,
//! else `%ProgramFiles%\dotnet`. It never looks where .NET is put for one person.
//!
//! But a `hostfxr.dll` that is already in the process comes before all of these. So before an add-in starts, we read which
//! .NET it needs, and load `hostfxr.dll` from the first folder that has it: nethost's folders in nethost's order, then the
//! person's. We do that for nethost's own folders too, because the nethost in Excel-DNA 1.9 is that of .NET 5, which doesn't
//! know `DOTNET_ROOT_X64`. No environment variable changes, so programs that DNA Calc starts find .NET as they always do.
//!
//! One process runs one .NET. Once an add-in has started it, later add-ins get that one, as in Excel.
use std::path::{Path, PathBuf};

const RUNTIME: &str = "Microsoft.NETCore.App";
const DESKTOP: &str = "Microsoft.WindowsDesktop.App";

/// A version's numbers; a preview (`10.0.0-rc.1`) comes before its release.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Version {
    numbers: [u32; 3],
    release: bool,
    preview: String,
}
impl Version {
    fn read(text: &str) -> Option<Self> {
        let text = text.split('+').next()?;
        let (numbers, preview) = text.split_once('-').unwrap_or((text, ""));
        let mut parts = numbers.split('.').map(|part| part.parse().ok());
        let numbers = [parts.next()??, parts.next()??, parts.next()??];
        parts.next().is_none().then(|| Self { numbers, release: preview.is_empty(), preview: preview.into() })
    }
}

/// How far from the version it names an add-in may go (.NET's `rollForward`). Which of several it then takes is .NET's matter.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Reach {
    Exact,
    Patch,
    Minor,
    Major,
}
impl Reach {
    fn read(text: &str) -> Option<Self> {
        Some(match text.to_ascii_lowercase().as_str() {
            "disable" => Self::Exact,
            "latestpatch" => Self::Patch,
            "minor" | "latestminor" => Self::Minor,
            "major" | "latestmajor" => Self::Major,
            _ => return None,
        })
    }
    fn allows(self, asked: &Version, there: &Version) -> bool {
        let same = match self {
            Self::Exact => return asked == there,
            Self::Patch => 2,
            Self::Minor => 1,
            Self::Major => 0,
        };
        there >= asked && asked.numbers[..same] == there.numbers[..same]
    }
}

/// The parts of .NET that an add-in asks for.
#[derive(Debug, PartialEq)]
pub(crate) struct Need(Vec<(String, Version, Reach)>);
impl Need {
    /// `everywhere`: `DOTNET_ROLL_FORWARD`, which .NET puts before what an add-in says.
    fn new(asked: Vec<(String, Version, Reach)>, everywhere: Option<&str>) -> Option<Self> {
        let everywhere = everywhere.and_then(Reach::read);
        let mut all: Vec<_> = asked.into_iter().map(|(name, version, reach)| (name, version, everywhere.unwrap_or(reach))).collect();
        // The desktop part stands on the plain runtime of its own version.
        if let Some((_, version, reach)) = all.iter().find(|one| one.0 == DESKTOP).cloned()
            && !all.iter().any(|one| one.0 == RUNTIME)
        {
            all.push((RUNTIME.into(), version, reach));
        }
        (!all.is_empty()).then_some(Self(all))
    }

    /// From the first tag of an Excel-DNA add-in's `.dna`, as Excel-DNA's own host reads it. `settings` finds the file that
    /// `CustomRuntimeConfiguration` names. None for the .NET Framework.
    pub(crate) fn of_dna(dna: &str, settings: impl FnOnce(&str) -> Option<Vec<u8>>, everywhere: Option<&str>) -> Option<Self> {
        let tag = &dna[dna.find("<DnaLibrary")?..];
        let tag = &tag[..tag.find('>')?];
        let value = |name: &str| {
            let after = tag.split_once(&format!("{name}="))?.1;
            let quote = after.chars().next().filter(|quote| matches!(quote, '"' | '\''))?;
            after[1..].split_once(quote).map(|(value, _)| value).filter(|value| !value.is_empty())
        };
        if let Some(name) = value("CustomRuntimeConfiguration") {
            return Self::of_settings(&settings(name)?, everywhere);
        }
        let numbers = value("RuntimeVersion").unwrap_or("v6.0").strip_prefix('v')?;
        let major: u32 = numbers.split('.').next()?.parse().ok().filter(|major| *major >= 5)?;
        let version = match value("RuntimeFrameworkVersion") {
            Some(version) => Version::read(version)?,
            None if major >= 7 => Version::read(&format!("{major}.0.0"))?,
            None => Version::read("6.0.2")?,
        };
        let reach = value("RollForward").map_or(Some(Reach::Minor), Reach::read)?;
        Self::new(vec![(DESKTOP.into(), version, reach)], everywhere)
    }

    /// From a `.runtimeconfig.json`.
    pub(crate) fn of_settings(json: &[u8], everywhere: Option<&str>) -> Option<Self> {
        let json: serde_json::Value = serde_json::from_slice(json.strip_prefix(b"\xef\xbb\xbf").unwrap_or(json)).ok()?;
        let options = json.get("runtimeOptions")?;
        let general = options.get("rollForward").map_or(Some(Reach::Minor), |reach| Reach::read(reach.as_str()?))?;
        let several = options.get("frameworks").and_then(|all| all.as_array()).into_iter().flatten();
        let asked = options.get("framework").into_iter().chain(several).map(|one| {
            let reach = one.get("rollForward").map_or(Some(general), |reach| Reach::read(reach.as_str()?))?;
            Some((one.get("name")?.as_str()?.to_owned(), Version::read(one.get("version")?.as_str()?)?, reach))
        });
        Self::new(asked.collect::<Option<_>>()?, everywhere)
    }
}

/// The versions that a folder has, each a folder of its own.
fn versions(folder: &Path) -> Vec<(Version, PathBuf)> {
    let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
    entries.filter_map(|entry| Some((Version::read(entry.file_name().to_str()?)?, entry.path()))).collect()
}

/// Whether a library is for the processor DNA Calc is built for, x64: the folder of one person has no place per processor.
fn is_x64(library: &Path) -> bool {
    use std::io::{Read, Seek, SeekFrom};
    let read = || {
        let mut file = std::fs::File::open(library).ok()?;
        let (mut place, mut head) = ([0; 4], [0; 6]);
        file.seek(SeekFrom::Start(60)).ok()?;
        file.read_exact(&mut place).ok()?;
        file.seek(SeekFrom::Start(u32::from_le_bytes(place).into())).ok()?;
        file.read_exact(&mut head).ok()?;
        Some(head)
    };
    read() == Some([b'P', b'E', 0, 0, 0x64, 0x86])
}

/// The `hostfxr.dll` of a .NET folder that has all that is needed.
fn library_of(root: &Path, need: &Need) -> Option<PathBuf> {
    let there = |(name, asked, reach): &(String, Version, Reach)| {
        versions(&root.join("shared").join(name))
            .iter()
            .any(|(version, folder)| reach.allows(asked, version) && folder.join(format!("{name}.deps.json")).is_file())
    };
    if !need.0.iter().all(there) {
        return None;
    }
    // .NET takes the newest one.
    let library = versions(&root.join("host").join("fxr")).into_iter().max()?.1.join("hostfxr.dll");
    is_x64(&library).then_some(library)
}

/// Where .NET can be.
struct Places {
    /// What `DOTNET_ROOT_X64` or `DOTNET_ROOT` names.
    named: Option<PathBuf>,
    /// The whole PC's, as its installer registered it.
    registered: Option<PathBuf>,
    /// `%ProgramFiles%`
    programs: Option<PathBuf>,
    /// `%LOCALAPPDATA%`
    person: Option<PathBuf>,
}
impl Places {
    /// In order of use.
    fn folders(&self) -> Vec<PathBuf> {
        let programs = self.programs.as_ref().map(|programs| {
            // On an ARM PC the .NET for x64 programs has a folder of its own.
            let (all, x64) = (programs.join("dotnet"), programs.join("dotnet").join("x64"));
            if x64.is_dir() { x64 } else { all }
        });
        let person = ["Microsoft", "dotnetup"].map(|name| Some(self.person.as_ref()?.join(name).join("dotnet")));
        [self.named.clone(), self.registered.clone(), programs].into_iter().chain(person).flatten().collect()
    }
}

/// The `hostfxr.dll` to load before an add-in starts. None when the one in the process will do, or when no folder has what
/// the add-in needs: then .NET says so. `loaded` is the one that a failed start of another add-in left in the process.
fn library_to_load(folders: &[PathBuf], need: &Need, loaded: Option<&Path>) -> Option<PathBuf> {
    // <root>/host/fxr/<version>/hostfxr.dll
    let will_do = loaded.and_then(|library| library.ancestors().nth(4)).is_some_and(|root| library_of(root, need).is_some());
    if will_do { None } else { folders.iter().find_map(|root| library_of(root, need)) }
}

#[cfg(windows)]
mod process {
    use super::*;
    use crate::sys::wide;
    use std::ffi::{OsStr, OsString, c_void};

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LoadLibraryExW(path: *const u16, file: *mut c_void, flags: u32) -> *mut c_void;
        fn GetModuleHandleW(name: *const u16) -> *mut c_void;
        fn GetModuleFileNameW(module: *mut c_void, path: *mut u16, length: u32) -> u32;
        fn FreeLibrary(module: *mut c_void) -> i32;
    }
    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn RegGetValueW(root: isize, key: *const u16, name: *const u16, flags: u32, kind: *mut u32, data: *mut c_void, size: *mut u32) -> i32;
    }

    fn module(name: &str) -> Option<*mut c_void> {
        let module = unsafe { GetModuleHandleW(wide(OsStr::new(name)).as_ptr()) };
        (!module.is_null()).then_some(module)
    }

    fn file_of(module: *mut c_void) -> Option<PathBuf> {
        use std::os::windows::ffi::OsStringExt;
        let mut path = vec![0u16; 32768];
        let length = unsafe { GetModuleFileNameW(module, path.as_mut_ptr(), path.len() as u32) } as usize;
        (length != 0 && length < path.len()).then(|| OsString::from_wide(&path[..length]).into())
    }

    /// .NET's installer writes the folder into the 32-bit part of the registry, whatever the processor.
    fn registered() -> Option<PathBuf> {
        const LOCAL_MACHINE: isize = 0x8000_0002_u32 as i32 as isize;
        const TEXT_IN_32_BIT_PART: u32 = 0x2 | 0x2_0000;
        let (key, name) = (r"SOFTWARE\dotnet\Setup\InstalledVersions\x64", "InstallLocation");
        let (key, name) = (wide(OsStr::new(key)), wide(OsStr::new(name)));
        let mut text = vec![0u16; 32768];
        let mut size = text.len() as u32 * 2;
        let code = unsafe {
            RegGetValueW(LOCAL_MACHINE, key.as_ptr(), name.as_ptr(), TEXT_IN_32_BIT_PART, std::ptr::null_mut(), text.as_mut_ptr().cast(), &mut size)
        };
        let end = text.iter().position(|unit| *unit == 0)?;
        (code == 0 && end > 0).then(|| String::from_utf16_lossy(&text[..end]).into())
    }

    fn places() -> Places {
        let folder = |name: &str| std::env::var_os(name).filter(|value| !value.is_empty()).map(PathBuf::from);
        // As .NET does, pass over one that isn't there.
        let named = |name: &str| folder(name).filter(|folder| folder.exists());
        Places {
            named: named("DOTNET_ROOT_X64").or_else(|| named("DOTNET_ROOT")),
            registered: registered(),
            programs: folder("ProgramFiles"),
            person: folder("LOCALAPPDATA"),
        }
    }

    pub(crate) fn everywhere() -> Option<String> {
        std::env::var("DOTNET_ROLL_FORWARD").ok()
    }

    /// Before the add-in that needs it starts.
    pub(crate) fn prepare(need: &Need) {
        if module("coreclr.dll").is_some() || module("hostpolicy.dll").is_some() {
            return; // .NET runs already.
        }
        let left = module("hostfxr.dll");
        let Some(library) = library_to_load(&places().folders(), need, left.and_then(file_of).as_deref()) else { return };
        // No .NET has started, so nobody runs code of the one that was left. An add-in asks for it afresh at each start.
        for _ in 0..16 {
            let Some(left) = module("hostfxr.dll") else { break };
            unsafe { FreeLibrary(left) };
        }
        // Never released: .NET cannot be unloaded. 0x1100: its own folder and the safe ones.
        let loaded = unsafe { LoadLibraryExW(wide(library.as_os_str()).as_ptr(), std::ptr::null_mut(), 0x1100) };
        calc_xll_abi::log(|| match loaded.is_null() {
            true => format!(".NET from {} did not load: {}", library.display(), std::io::Error::last_os_error()),
            false => format!(".NET from {}", library.display()),
        });
    }
}
#[cfg(windows)]
pub(crate) use process::{everywhere, prepare};

/// The settings file of a COM add-in or server made for .NET 6 or later: `Name.comhost.dll` has `Name.runtimeconfig.json`.
fn com_settings(library: &Path) -> Option<PathBuf> {
    let name = library.file_name()?.to_str()?;
    let end = name.len().checked_sub(".comhost.dll".len())?;
    let stem = name.get(..end).filter(|_| name[end..].eq_ignore_ascii_case(".comhost.dll"))?;
    Some(library.with_file_name(format!("{stem}.runtimeconfig.json")))
}

/// Before Windows creates an object of this COM library: see that it finds the .NET it needs, if any, and that its
/// mistakes don't end the program.
#[cfg(windows)]
pub fn prepare_com_library(library: &Path) {
    crate::sys::outlive_invalid_arguments();
    let settings = com_settings(library).and_then(|file| std::fs::read(file).ok());
    if let Some(need) = settings.and_then(|settings| Need::of_settings(&settings, everywhere().as_deref())) {
        prepare(&need);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dna(tag: &str) -> Option<Need> {
        Need::of_dna(&format!("<?xml version=\"1.0\"?>\n<DnaLibrary Name=\"A\" {tag}>\n</DnaLibrary>"), |_| None, None)
    }

    /// A folder of .NET with these versions of both parts.
    fn install(root: &Path, versions: &[&str]) {
        for version in versions {
            for name in [RUNTIME, DESKTOP] {
                let folder = root.join("shared").join(name).join(version);
                std::fs::create_dir_all(&folder).unwrap();
                std::fs::write(folder.join(format!("{name}.deps.json")), "{}").unwrap();
            }
            write_library(root, version, 0x8664);
        }
    }

    fn write_library(root: &Path, version: &str, machine: u16) {
        let folder = root.join("host/fxr").join(version);
        std::fs::create_dir_all(&folder).unwrap();
        let mut bytes = vec![0; 64];
        bytes[60] = 64;
        bytes.extend(b"PE\0\0");
        bytes.extend(machine.to_le_bytes());
        std::fs::write(folder.join("hostfxr.dll"), bytes).unwrap();
    }

    struct Computer(PathBuf);
    impl Computer {
        fn new(name: &str) -> Self {
            let root = std::env::temp_dir().join(format!("dnacalc-dotnet-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            Self(root)
        }
        fn whole_pc(&self) -> PathBuf {
            self.0.join("programs/dotnet")
        }
        fn person(&self) -> PathBuf {
            self.0.join("person/Microsoft/dotnet")
        }
        fn places(&self) -> Places {
            Places { named: None, registered: None, programs: Some(self.0.join("programs")), person: Some(self.0.join("person")) }
        }
        fn step(&self, tag: &str) -> Option<PathBuf> {
            library_to_load(&self.places().folders(), &dna(tag).unwrap(), None)
        }
    }
    impl Drop for Computer {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    fn library(root: &Path, version: &str) -> PathBuf {
        root.join("host").join("fxr").join(version).join("hostfxr.dll")
    }

    #[test]
    fn the_whole_pcs_net_is_used_when_it_will_do_and_the_persons_when_it_wont() {
        let computer = Computer::new("order");
        assert_eq!(computer.step("RuntimeVersion=\"v10.0\""), None, "no .NET at all");
        install(&computer.person(), &["10.0.1"]);
        let persons = Some(library(&computer.person(), "10.0.1"));
        assert_eq!(computer.step("RuntimeVersion=\"v10.0\""), persons, "only the person's");
        install(&computer.whole_pc(), &["8.0.11"]);
        assert_eq!(computer.step("RuntimeVersion=\"v10.0\""), persons, "the whole PC has an older one");
        assert_eq!(computer.step("RuntimeVersion=\"v8.0\""), Some(library(&computer.whole_pc(), "8.0.11")), "each version is somewhere");
        assert_eq!(computer.step("RuntimeVersion=\"v9.0\""), None, "a version that is nowhere");
        assert_eq!(computer.step("RuntimeVersion=\"v9.0\" RollForward=\"Major\""), persons);
        install(&computer.whole_pc(), &["10.0.0"]);
        assert_eq!(computer.step("RuntimeVersion=\"v10.0\""), Some(library(&computer.whole_pc(), "10.0.0")), "both have it");
    }

    #[test]
    fn a_named_or_registered_folder_comes_first_and_hides_nothing() {
        let computer = Computer::new("named");
        let (named, registered) = (computer.0.join("named"), computer.0.join("registered"));
        install(&named, &["8.0.0"]);
        install(&registered, &["9.0.0"]);
        install(&computer.person(), &["10.0.0"]);
        let folders = Places { named: Some(named.clone()), registered: Some(registered.clone()), ..computer.places() }.folders();
        let step = |version: &str| library_to_load(&folders, &dna(&format!("RuntimeVersion='{version}'")).unwrap(), None);
        assert_eq!(step("v8.0"), Some(library(&named, "8.0.0")));
        assert_eq!(step("v9.0"), Some(library(&registered, "9.0.0")));
        assert_eq!(step("v10.0"), Some(library(&computer.person(), "10.0.0")));
    }

    #[test]
    fn a_library_left_by_a_failed_start_is_replaced_only_when_it_wont_do() {
        let computer = Computer::new("left");
        install(&computer.whole_pc(), &["8.0.0"]);
        install(&computer.person(), &["10.0.0"]);
        let folders = computer.places().folders();
        let left = library(&computer.whole_pc(), "8.0.0");
        let step = |version: &str, left: &Path| library_to_load(&folders, &dna(&format!("RuntimeVersion=\"{version}\"")).unwrap(), Some(left));
        assert_eq!(step("v8.0", &left), None);
        assert_eq!(step("v10.0", &left), Some(library(&computer.person(), "10.0.0")));
        // And back: .NET would now look only in the person's folder.
        assert_eq!(step("v8.0", &library(&computer.person(), "10.0.0")), Some(left.clone()));
    }

    #[test]
    fn an_unusable_folder_is_passed_over() {
        let computer = Computer::new("unusable");
        let person = computer.person();
        install(&person, &["10.0.0"]);
        // Another processor's.
        write_library(&person, "10.0.0", 0xAA64);
        assert_eq!(computer.step("RuntimeVersion=\"v10.0\""), None);
        write_library(&person, "10.0.0", 0x8664);
        assert_ne!(computer.step("RuntimeVersion=\"v10.0\""), None);
        // Without the desktop part.
        std::fs::remove_file(person.join("shared").join(DESKTOP).join("10.0.0").join(format!("{DESKTOP}.deps.json"))).unwrap();
        assert_eq!(computer.step("RuntimeVersion=\"v10.0\""), None);
    }

    #[test]
    fn what_an_add_in_needs_is_read_as_excel_dna_and_net_read_it() {
        let asked = |need: Option<Need>| need.map(|need| (need.0[0].1.numbers, need.0[0].2, need.0.len()));
        assert_eq!(asked(dna("")), Some(([6, 0, 2], Reach::Minor, 2)));
        assert_eq!(asked(dna("RuntimeVersion=\"v6.0\"")), Some(([6, 0, 2], Reach::Minor, 2)));
        assert_eq!(asked(dna("RuntimeVersion=\"v8.0\" RollForward=\"LatestMajor\"")), Some(([8, 0, 0], Reach::Major, 2)));
        assert_eq!(asked(dna("RuntimeVersion=\"v8.0\" RuntimeFrameworkVersion=\"8.0.5\" RollForward=\"Disable\"")), Some(([8, 0, 5], Reach::Exact, 2)));
        assert_eq!(asked(dna("RuntimeVersion=\"v4.0\"")), None, "the .NET Framework");
        assert_eq!(asked(Need::of_dna("not a .dna", |_| None, None)), None);
        let settings = br#"{"runtimeOptions": {"tfm": "net8.0", "rollForward": "LatestMinor", "frameworks": [
            {"name": "Microsoft.NETCore.App", "version": "8.0.0"}, {"name": "Microsoft.WindowsDesktop.App", "version": "8.0.1"}]}}"#;
        assert_eq!(asked(Need::of_settings(settings, None)), Some(([8, 0, 0], Reach::Minor, 2)));
        let own = Need::of_dna("<DnaLibrary CustomRuntimeConfiguration=\"my.json\">", |name| (name == "my.json").then(|| settings.to_vec()), Some("Major"));
        assert_eq!(asked(own), Some(([8, 0, 0], Reach::Major, 2)));
        assert_eq!(asked(Need::of_settings(br#"{"runtimeOptions": {"includedFrameworks": []}}"#, None)), None, "brings its own .NET");
    }

    #[test]
    fn previews_and_reaches_are_as_in_net() {
        let allows = |reach: Reach, asked: &str, there: &str| reach.allows(&Version::read(asked).unwrap(), &Version::read(there).unwrap());
        assert!(!allows(Reach::Major, "10.0.0", "10.0.0-rc.1"));
        assert!(allows(Reach::Major, "10.0.0", "11.0.0-preview.2"));
        assert!(allows(Reach::Minor, "8.0.2", "8.1.0") && !allows(Reach::Minor, "8.0.2", "9.0.0"));
        assert!(allows(Reach::Patch, "8.0.2", "8.0.3") && !allows(Reach::Patch, "8.0.2", "8.1.0"));
        assert!(allows(Reach::Exact, "8.0.2", "8.0.2") && !allows(Reach::Exact, "8.0.2", "8.0.3"));
        assert_eq!(Version::read("dotnet"), None);
    }

    #[test]
    fn only_a_net_com_library_has_a_settings_file() {
        let of = |name: &str| com_settings(&Path::new("folder").join(name));
        assert_eq!(of("My.Add-in.comhost.dll"), Some(Path::new("folder").join("My.Add-in.runtimeconfig.json")));
        assert_eq!(of("mscoree.dll"), None);
        assert_eq!(of("é.dll"), None);
    }

    /// `DNACALC_DOTNET_XLLS`: Excel-DNA add-ins, each with `=` and a part of the name of the .NET folder it has to get, or
    /// nothing when it has to fail. They start in this order. Each writes the place of its .NET into a .txt beside it.
    /// Set LOCALAPPDATA to a folder with Microsoft\\dotnet in it to try one person's .NET.
    #[cfg(windows)]
    #[test]
    #[ignore = "needs Excel-DNA add-ins and .NET"]
    fn excel_dna_add_ins_get_their_net() {
        let host = crate::XllHost::new(0);
        let before = std::env::var_os("DOTNET_ROOT");
        for one in std::env::var("DNACALC_DOTNET_XLLS").expect("add-ins").split(';') {
            let (xll, folder) = one.split_once('=').expect("add-in=folder");
            let place = Path::new(xll).with_extension("txt");
            let _ = std::fs::remove_file(&place);
            let result = host.load(Path::new(xll));
            let place = std::fs::read_to_string(place).unwrap_or_default();
            println!("{xll}: {result:?}, {place}");
            assert_eq!(result.is_ok(), !folder.is_empty(), "{xll}");
            assert!(place.contains(folder), "{xll}: {place}");
        }
        assert_eq!(std::env::var_os("DOTNET_ROOT"), before);
        finds_the_function_wizard(&host);
        // .NET doesn't leave a process in order.
        use std::io::Write;
        println!("all as expected");
        std::io::stdout().flush().unwrap();
        crate::end_process(0);
    }

    /// Excel-DNA's `IsInFunctionWizard` is true while a person explores or types a formula, and false in the sheet and in a
    /// search.
    #[cfg(windows)]
    fn finds_the_function_wizard(host: &crate::XllHost) {
        use calc_func::value::{CalcValue, CellKey, CoreRef, ReferenceLike};
        use calc_func::{CallPurpose, UserFunctionContext};
        struct For(CallPurpose);
        impl UserFunctionContext for For {
            fn caller(&self) -> Option<CellKey> {
                None
            }
            fn refuse(&mut self, reason: &'static str) -> String {
                reason.into()
            }
            fn values_of(&mut self, _: &ReferenceLike) -> Result<CalcValue, String> {
                Err("no references here".into())
            }
            fn worksheet_function(&mut self, _: &str, _: &[CalcValue]) -> Result<CalcValue, String> {
                Err("no worksheet functions here".into())
            }
            fn purpose(&self) -> CallPurpose {
                self.0
            }
        }
        let table = host.functions().unwrap();
        let function = table.bind(None, "InWizard").and_then(|own| table.resolve(own)).expect("the add-in has it");
        use CallPurpose::{Calculation, Entry, Exploring, Search};
        for (purpose, wanted) in [(Calculation, "sheet 3"), (Exploring, "wizard"), (Search, "sheet 3"), (Entry, "wizard"), (Calculation, "sheet 3")] {
            let told = function.call_with_context(&[CalcValue::number(3.)], &mut For(purpose)).unwrap();
            let CoreRef::Text(word) = told.core_ref() else { panic!("{purpose:?} {told:?}") };
            assert_eq!(word.to_string_lossy(), wanted, "{purpose:?}");
        }
        println!("it finds the function wizard while a person explores");
    }
}
