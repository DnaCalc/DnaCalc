//! A Windows Excel-DNA add-in on Linux, as it is (docs/architecture/WINDOWS_COMPATIBILITY.md): its .NET parts are taken
//! out of the Windows `.xll` and put behind our native Excel-DNA host. Only with Windows compatibility on.
//!
//! A .NET COM add-in (a `.dll`) runs the same way: an add-in of ours, `dotnet/ComAddIn.cs`, starts its class and does for it what
//! Excel does for a registered one. The `.dll` stays where it is.
//!
//! The file is read as data and nothing in it is trusted to be well-formed.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write as _;
use std::os::unix::fs::{DirBuilderExt as _, OpenOptionsExt as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use sha2::{Digest as _, Sha256};

/// Our own Excel-DNA parts, which take the place of the ones in the add-in: the native host first.
const HOST: &str = "ExcelDna.Host.Linux.so";
const PARTS: [&str; 3] = ["ExcelDna.Integration.dll", "ExcelDna.Loader.dll", "ExcelDna.ManagedHost.dll"];
/// Excel's objects for the add-in's macros. Without it only its functions work.
const OBJECTS: &str = "DnaCalc.Excel.dll";
/// Starts a .NET COM add-in, whose file it finds in [`COM_FILE`], with the folder `excel-dna` below it.
const COM_ADDIN: &str = "DnaCalc.ComAddIn.dll";
const COM_FILE: &str = "comaddin.txt";
/// Our stand-ins for the libraries that an add-in may count on Office to have.
/// The last one is Windows' own, and has message boxes only.
const INTEROP: [&str; 6] = [
    "Microsoft.Office.Interop.Excel.dll",
    "office.dll",
    "Microsoft.Vbe.Interop.dll",
    "stdole.dll",
    "Extensibility.dll",
    "System.Windows.Forms.dll",
];
/// The most parts that one add-in may have.
const MOST_PARTS: usize = 65_536;
/// Names the folder with these files.
const FOLDER_VARIABLE: &str = "DNACALC_EXCEL_DNA";
/// The most that all the parts of one add-in may hold together, unpacked.
const LIMIT: usize = 512 << 20;

/// What came of a Windows add-in: the file to load, and what in it will not work here.
pub struct Rebuilt {
    pub file: PathBuf,
    pub notes: Vec<String>,
}

/// Whether the file is a Windows program file.
pub fn is_windows_file(path: &Path) -> bool {
    use std::io::Read;
    let mut magic = [0; 2];
    std::fs::File::open(path).and_then(|mut file| file.read_exact(&mut magic)).is_ok() && &magic == b"MZ"
}

/// Make an add-in for this computer of the Windows Excel-DNA add-in or .NET COM add-in at `path`.
pub fn rebuild(path: &Path) -> Result<Rebuilt, String> {
    let cache = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .filter(|folder| folder.is_absolute())
        .or_else(|| std::env::home_dir().map(|home| home.join(".cache")))
        .ok_or("there is no home folder to keep the add-in's parts in")?;
    rebuild_with(path, &host_folder()?, &cache.join("dnacalc/windows-addins"))
}

/// The folder `excel-dna` that comes with DNA Calc.
fn host_folder() -> Result<PathBuf, String> {
    let named = std::env::var_os(FOLDER_VARIABLE).map(PathBuf::from);
    let beside = std::env::current_exe().ok().and_then(|exe| Some(exe.canonicalize().ok()?.parent()?.to_owned()));
    let data = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).filter(|folder| folder.is_absolute())
        .or_else(|| std::env::home_dir().map(|home| home.join(".local/share")));
    let places = match named {
        Some(named) => vec![named],
        None => beside.iter().flat_map(|beside| {
            ["excel-dna", "../share/dna-calc/excel-dna", "../share/dnacalc/excel-dna"].map(|place| beside.join(place))
        })
            .chain(data.map(|data| data.join("dnacalc/excel-dna"))).collect(),
    };
    places.iter().find(|place| place.join(HOST).is_file()).cloned().ok_or_else(|| {
        let places: Vec<_> = places.iter().map(|place| place.display().to_string()).collect();
        format!(
            "DNA Calc's Excel-DNA files are not installed, and a Windows add-in needs them. They were looked for in {}",
            places.join(" and ")
        )
    })
}

fn rebuild_with(path: &Path, host: &Path, cache: &Path) -> Result<Rebuilt, String> {
    let failed = |why: String| format!("{}: {why}", path.display());
    let read = |file: &Path| std::fs::read(file).map_err(|why| format!("{}: {why}", file.display()));
    let whole = std::fs::canonicalize(path).map_err(|why| failed(why.to_string()))?;
    let stem = whole.file_stem().and_then(|stem| stem.to_str()).ok_or_else(|| failed("its name is not text".into()))?;
    let parts = if is_dll(&whole) { com_parts(&whole) } else { parts_of(&whole) }.map_err(failed)?;

    let mut files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    for part in PARTS {
        files.insert(part.into(), read(&host.join(part))?);
    }
    if host.join(OBJECTS).is_file() {
        files.insert(OBJECTS.into(), read(&host.join(OBJECTS))?);
    }
    let mut notes = parts.notes;
    let ours: Vec<_> = files.keys().map(|name| name.to_ascii_lowercase()).collect();
    for (name, content) in parts.files {
        // Its own Excel-DNA is for Windows, and our helper for a COM add-in is only for one.
        let helper = !is_dll(&whole) && [COM_FILE, COM_ADDIN].iter().any(|one| one.eq_ignore_ascii_case(&name));
        if !helper && !ours.contains(&name.to_ascii_lowercase()) {
            files.insert(name, content);
        }
    }
    if is_dll(&whole) {
        files.insert(COM_ADDIN.into(), read(&host.join(COM_ADDIN))?);
    }
    // The libraries that the add-in brings come before our stand-ins.
    let beside = |name: &str| is_dll(&whole) && whole.with_file_name(name).is_file();
    for name in INTEROP {
        if !files.keys().any(|held| held.eq_ignore_ascii_case(name)) && !beside(name) && host.join(name).is_file() {
            files.insert(name.into(), read(&host.join(name))?);
        }
    }
    files.insert(format!("{stem}.dna"), parts.dna.into_bytes());
    // Where it finds Microsoft's packages for what .NET Framework had built in.
    if let Some(told) = files.get_mut(COM_FILE) {
        told.extend(format!("\n{}\n", std::path::absolute(&host).unwrap_or_else(|_| host.to_path_buf()).display()).bytes());
    }
    // Its settings (app.config). A file beside the add-in comes before the one inside it.
    let mut settings = path.as_os_str().to_owned();
    settings.push(".config");
    if let Some(settings) = std::fs::read(settings).ok().or(parts.settings) {
        files.insert(format!("{stem}.xll.config"), settings);
    }
    let mut will_miss = misses(&files, &ours);
    if is_dll(&whole) {
        will_miss = misses(&BTreeMap::from([(format!("{stem}.dll"), read(&whole)?)]), &[]);
    }
    if !will_miss.is_empty() {
        notes.push(format!("It uses {}. What needs that will not work here.", will_miss.join(", ")));
    }

    let content = packed(read(&host.join(HOST))?, &files);
    let mut hasher = Sha256::new();
    hasher.update(whole.as_os_str().as_encoded_bytes());
    hasher.update([0]);
    hasher.update(&content);
    let folder = cache.join(hasher.finalize().iter().map(|byte| format!("{byte:02x}")).collect::<String>());
    let file = folder.join(format!("{stem}.xll"));
    // Another DNA Calc can have this file loaded, and a loaded add-in is known by its file: one that is there is never replaced.
    if std::fs::read(&file).ok().as_ref() != Some(&content) {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let next = folder.join(format!("{stem}.{}.{}.new", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        let own = |mode| {
            let mut options = std::fs::OpenOptions::new();
            options.write(true).create_new(true).mode(mode);
            options
        };
        let write = || -> std::io::Result<()> {
            match own(0o600).open(&next) {
                // A process with this number stopped half way.
                Err(why) if why.kind() == std::io::ErrorKind::AlreadyExists => {
                    std::fs::remove_file(&next)?;
                    own(0o600).open(&next)
                }
                opened => opened,
            }?
            .write_all(&content)
        };
        std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&folder)
            .and_then(|()| write())
            .and_then(|()| match std::fs::hard_link(&next, &file) {
                // Another DNA Calc was first, or a write was broken off.
                Err(why) if why.kind() == std::io::ErrorKind::AlreadyExists && std::fs::read(&file).ok().as_ref() != Some(&content) => {
                    std::fs::rename(&next, &file)
                }
                Err(why) if why.kind() == std::io::ErrorKind::AlreadyExists => std::fs::remove_file(&next),
                // A disk without hard links.
                Err(_) => std::fs::rename(&next, &file),
                _ => std::fs::remove_file(&next),
            })
            .map_err(|why| {
                let _ = std::fs::remove_file(&next);
                format!("{}: {why}", folder.display())
            })?;
    }
    Ok(Rebuilt { file, notes })
}

/// Our packed form (`ExcelDna.AddIn.Tasks.Linux`, PackExcelAddInLinux.cs): the native host, the files, and where they start.
fn packed(mut host: Vec<u8>, files: &BTreeMap<String, Vec<u8>>) -> Vec<u8> {
    let start = host.len() as u64;
    for (name, content) in files {
        host.extend((name.len() as u32).to_le_bytes());
        host.extend(name.as_bytes());
        host.extend((content.len() as u64).to_le_bytes());
        host.extend(content);
    }
    let length = host.len() as u64 - start;
    host.extend(start.to_le_bytes());
    host.extend(length.to_le_bytes());
    host.extend(b"EXCELDNAPACK-LNX\0");
    host
}

/// The add-in without its native part.
struct Parts {
    dna: String,
    files: Vec<(String, Vec<u8>)>,
    settings: Option<Vec<u8>>,
    notes: Vec<String>,
}

/// Whether the file is named as a COM add-in is.
fn is_dll(path: &Path) -> bool {
    path.extension().is_some_and(|end| end.eq_ignore_ascii_case("dll"))
}

/// A .NET COM add-in stays in its folder, with its settings and libraries: only its place goes into the file that we load.
fn com_parts(path: &Path) -> Result<Parts, String> {
    let bytes = std::fs::read(path).map_err(|why| why.to_string())?;
    let machine_code = "it is a Windows library of machine code. Windows compatibility can run a COM add-in that was made with .NET; \
                        another one runs on Windows only";
    let names = names_in(&bytes).ok_or(machine_code)?;
    if !names.split(|byte| *byte == 0).any(|name| name == b"IDTExtensibility2" || name == b"_IDTExtensibility2" || name == b"COMAddin") {
        return Err("it is a .NET library, but none of its classes is a COM add-in (IDTExtensibility2)".into());
    }
    let place = path.to_str().ok_or("its folder has a name that is not text")?;
    // The file that names the place has a line for it.
    if place.contains(char::is_control) {
        return Err("its folder has a name with control characters".into());
    }
    let name = attribute(path.file_stem().and_then(|stem| stem.to_str()).unwrap_or_default());
    Ok(Parts {
        dna: format!("<DnaLibrary Name=\"{name}\" RuntimeVersion=\"v10.0\"><ExternalLibrary Path=\"{COM_ADDIN}\" /></DnaLibrary>\n"),
        files: vec![(COM_FILE.into(), place.as_bytes().to_vec())],
        settings: None,
        notes: Vec::new(),
    })
}

/// The text as the value of an XML attribute.
fn attribute(text: &str) -> String {
    text.replace('&', "&amp;").replace('"', "&quot;").replace('\'', "&apos;").replace('<', "&lt;")
}

fn parts_of(path: &Path) -> Result<Parts, String> {
    let bytes = std::fs::read(path).map_err(|why| why.to_string())?;
    let image = Image::read(&bytes).ok_or("it is not a whole Windows program file")?;
    let beside = path.with_extension("dna");
    let packed = resources(&image).ok_or("its resources cannot be read")?;
    let is_exceldna = packed.iter().any(|one| one.name == "EXCELDNA.LOADER" || one.name == "EXCELDNA.MANAGEDHOST");
    if !is_exceldna && !beside.is_file() {
        return Err("it is a Windows add-in of machine code. Windows compatibility can run add-ins made with Excel-DNA; \
                    another one has to be built again for Linux"
            .into());
    }
    if let Some(main) = packed.iter().position(|one| one.kind == "DNA" && one.name == "__MAIN__") {
        return unpack(packed, main);
    }
    // Not packed: the .dna and the assemblies are beside the file.
    let dna = std::fs::read(&beside).map_err(|why| format!("{}: {why}", beside.display()))?;
    let folder = beside.parent().unwrap_or(Path::new("."));
    let mut files = Vec::new();
    let mut left = LIMIT;
    for entry in std::fs::read_dir(folder).map_err(|why| why.to_string())?.flatten() {
        let (name, file) = (entry.file_name(), entry.path());
        let Some(name) = name.to_str() else { continue };
        let ending = file.extension().and_then(|end| end.to_str()).unwrap_or_default().to_ascii_lowercase();
        if !file.is_file() || !(ending == "dll" || (ending == "dna" && file != beside)) {
            continue;
        }
        let size = entry.metadata().map_or(0, |about| about.len());
        let content = if size > left as u64 { None } else { std::fs::read(&file).ok() };
        if ending == "dll" && content.as_ref().is_some_and(|content| managed_name(content).is_none()) {
            continue;
        }
        let content = content.ok_or_else(|| format!("{} cannot be read, or the folder holds too much", file.display()))?;
        left = left.checked_sub(content.len()).ok_or("its folder holds too much")?;
        files.push((name.to_owned(), content));
    }
    let known: BTreeMap<_, _> = files.iter().map(|(name, _)| (name.to_ascii_uppercase(), name.clone())).collect();
    for (name, content) in &mut files {
        if name.to_ascii_lowercase().ends_with(".dna") {
            *content = for_this_host(&text(content), &known).into_bytes();
        }
    }
    Ok(Parts { dna: for_this_host(&text(&dna), &known), files, settings: None, notes: Vec::new() })
}

fn unpack(packed: Vec<Resource>, main: usize) -> Result<Parts, String> {
    let mut files = Vec::new();
    // What the .dna calls each part, and the file it becomes.
    let mut known = BTreeMap::new();
    let (mut native, mut languages) = (0, 0);
    let (mut dna, mut settings) = (String::new(), None);
    for (index, one) in packed.into_iter().enumerate() {
        let content = one.content?;
        if index == main {
            dna = text(&content);
            continue;
        }
        let name = match one.kind.as_str() {
            // A culture's own texts. Without them the add-in speaks its first language.
            "ASSEMBLY" if one.name.contains(".RESOURCES") => {
                languages += 1;
                continue;
            }
            "ASSEMBLY" => managed_name(&content).unwrap_or_else(|| format!("{}.dll", one.name)),
            "DNA" | "IMAGE" | "SOURCE" => one.name.clone(),
            "NATIVE_LIBRARY" => {
                native += 1;
                continue;
            }
            "CONFIG" => {
                settings = Some(content);
                continue;
            }
            _ => continue,
        };
        // A name with a folder in it would leave the add-in's own.
        if name.is_empty() || name.contains(['/', '\\']) || name.contains(char::is_control) || name.starts_with('.') {
            return Err(format!("a part of it has the name {name}"));
        }
        known.insert(one.name, name.clone());
        files.push((name, content));
    }
    for (name, content) in &mut files {
        if name.to_ascii_lowercase().ends_with(".dna") {
            *content = for_this_host(&text(content), &known).into_bytes();
        }
    }
    let mut notes = Vec::new();
    if native > 0 {
        notes.push("It brings libraries of machine code for Windows, which were left out.".into());
    }
    if languages > 0 {
        notes.push("Its texts in other languages were left out.".into());
    }
    Ok(Parts { dna: for_this_host(&dna, &known), files, settings, notes })
}

fn text(bytes: &[u8]) -> String {
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    String::from_utf8_lossy(bytes).into_owned()
}

/// The `.dna` as our host reads it: its parts are files in one folder, and a newer .NET will do.
fn for_this_host(dna: &str, known: &BTreeMap<String, String>) -> String {
    let mut out = String::with_capacity(dna.len());
    let mut rest = dna;
    while let Some((before, name, value, after)) = next_attribute(rest) {
        out.push_str(before);
        match name {
            "RollForward" => out.push_str("LatestMajor"),
            // One exact version of .NET, which is hardly ever the one here.
            "RuntimeFrameworkVersion" => {}
            "Path" => {
                let last = value.rsplit(['\\', '/']).next().unwrap_or(value);
                let part = value.strip_prefix("packed:").unwrap_or(last);
                match known.get(&part.to_ascii_uppercase()) {
                    Some(name) => out.push_str(&attribute(name)),
                    None => out.push_str(value),
                }
            }
            _ => out.push_str(value),
        }
        rest = after;
    }
    out.push_str(rest);
    out
}

/// The text up to the next attribute's value, the attribute's name, its value, and the text from its closing quote.
fn next_attribute(text: &str) -> Option<(&str, &str, &str, &str)> {
    let mut from = 0;
    loop {
        let equals = from + text[from..].find('=')?;
        let after = &text[equals + 1..];
        let value_at = equals + 1 + (after.len() - after.trim_start().len());
        let Some(quote) = text[value_at..].chars().next().filter(|quote| matches!(quote, '"' | '\'')) else {
            from = equals + 1;
            continue;
        };
        let start = value_at + 1;
        let end = start + text[start..].find(quote)?;
        let name = text[..equals].trim_end().rsplit(|c: char| !c.is_alphanumeric()).next().unwrap_or_default();
        return Some((&text[..start], name, &text[start..end], &text[end..]));
    }
}

/// What the add-in's assemblies name that this computer does not have, in words for a person.
fn misses(files: &BTreeMap<String, Vec<u8>>, ours: &[String]) -> Vec<&'static str> {
    const SIGNS: [(&str, &str); 9] = [
        ("System.Windows.Forms", "Windows Forms"),
        ("PresentationFramework", "WPF"),
        ("System.Drawing.Common", "Windows' drawing"),
        ("RegistryKey", "the Windows registry"),
        ("ReleaseComObject", "Marshal.ReleaseComObject"),
        ("user32.dll", "Windows' own libraries"),
        ("user32", "Windows' own libraries"),
        ("kernel32.dll", "Windows' own libraries"),
        ("kernel32", "Windows' own libraries"),
    ];
    let mut found = BTreeSet::new();
    for (name, content) in files {
        let name = name.to_ascii_lowercase();
        // Excel-DNA's own additions ask before they use such a thing.
        if ours.contains(&name) || name.starts_with("exceldna.") || !name.ends_with(".dll") {
            continue;
        }
        let Some(names) = names_in(content) else { continue };
        let has = |sign: &str| names.split(|byte| *byte == 0).any(|one| one.eq_ignore_ascii_case(sign.as_bytes()));
        for (index, (sign, _)) in SIGNS.iter().enumerate() {
            // Message boxes work.
            if index == 0 && !["Form", "Control", "UserControl", "Clipboard", "OpenFileDialog"].into_iter().any(has) {
                continue;
            }
            if has(sign) {
                found.insert(index);
            }
        }
    }
    let mut words: Vec<_> = found.into_iter().map(|index| SIGNS[index].1).collect();
    words.dedup();
    words
}

/// The parts of a Windows program file that are read here.
struct Image<'a> {
    bytes: &'a [u8],
    /// Where the data directories start, and how many there are.
    directories: (usize, usize),
    /// Each section's address, size and place in the file.
    sections: Vec<(u32, u32, u32)>,
}

fn u16_at(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(bytes.get(at..at.checked_add(2)?)?.try_into().ok()?))
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at.checked_add(4)?)?.try_into().ok()?))
}

impl<'a> Image<'a> {
    fn read(bytes: &'a [u8]) -> Option<Self> {
        let pe = u32_at(bytes, 0x3c)? as usize;
        if !bytes.starts_with(b"MZ") || bytes.get(pe..pe.checked_add(4)?)? != b"PE\0\0" {
            return None;
        }
        let optional = pe + 24;
        let count_at = optional + match u16_at(bytes, optional)? {
            0x10b => 92,
            0x20b => 108,
            _ => return None,
        };
        let table = optional + usize::from(u16_at(bytes, pe + 20)?);
        let sections = (0..usize::from(u16_at(bytes, pe + 6)?)).map(|index| {
            let at = table + index * 40;
            Some((u32_at(bytes, at + 12)?, u32_at(bytes, at + 16)?, u32_at(bytes, at + 20)?))
        }).collect::<Option<_>>()?;
        Some(Self { bytes, directories: (count_at + 4, u32_at(bytes, count_at)? as usize), sections })
    }

    /// The bytes from an address of the loaded program to the end of its section.
    fn at(&self, address: u32) -> Option<&'a [u8]> {
        self.sections.iter().find_map(|(start, size, place)| {
            let inside = address.checked_sub(*start).filter(|inside| inside < size)?;
            let section = self.bytes.get(*place as usize..)?;
            section.get(..(*size as usize).min(section.len()))?.get(inside as usize..)
        })
    }

    fn directory(&self, index: usize) -> Option<&'a [u8]> {
        let address = u32_at(self.bytes, self.directories.0 + index * 8).filter(|address| index < self.directories.1 && *address != 0)?;
        self.at(address)
    }
}

struct Resource {
    kind: String,
    name: String,
    content: Result<Vec<u8>, String>,
}

/// The resources whose type has a name: Windows' own types have numbers.
fn resources(image: &Image<'_>) -> Option<Vec<Resource>> {
    let Some(tree) = image.directory(2) else { return Some(Vec::new()) };
    // (its name, whether it is a folder, its place)
    let entries = |at: usize| -> Option<Vec<(Option<String>, bool, usize)>> {
        let count = usize::from(u16_at(tree, at + 12)?) + usize::from(u16_at(tree, at + 14)?);
        (0..count).map(|index| {
            let entry = at + 16 + index * 8;
            let (name, to) = (u32_at(tree, entry)?, u32_at(tree, entry + 4)?);
            let name = if name >> 31 == 1 {
                let name = (name & 0x7fff_ffff) as usize;
                let units = (0..usize::from(u16_at(tree, name)?)).map(|unit| u16_at(tree, name + 2 + unit * 2));
                Some(String::from_utf16_lossy(&units.collect::<Option<Vec<_>>>()?))
            } else {
                None
            };
            Some((name, to >> 31 == 1, (to & 0x7fff_ffff) as usize))
        }).collect()
    };
    let mut all = Vec::new();
    // Many entries can name the same packed bytes.
    let mut left = LIMIT;
    for (kind, _, names) in entries(0)?.into_iter().filter(|(kind, folder, _)| kind.is_some() && *folder) {
        let kind = kind?;
        let (plain, is_lzma) = kind.strip_suffix("_LZMA").map_or((kind.as_str(), false), |plain| (plain, true));
        for (name, folder, languages) in entries(names)? {
            let (Some(name), true) = (name, folder) else { continue };
            let (_, false, leaf) = entries(languages)?.into_iter().next()? else { return None };
            let content = image.at(u32_at(tree, leaf)?)?.get(..u32_at(tree, leaf + 4)? as usize)?;
            // What is only counted is not unpacked.
            let used = matches!(plain, "ASSEMBLY" | "DNA" | "IMAGE" | "SOURCE" | "CONFIG") && !name.contains(".RESOURCES");
            let content = match (used, is_lzma) {
                (false, _) => Ok(Vec::new()),
                (true, true) => decompress(content, left),
                (true, false) if content.len() > left => Err("the add-in holds too much".into()),
                (true, false) => Ok(content.to_vec()),
            }
            .map_err(|why| format!("{name}: {why}"));
            left -= content.as_ref().map_or(0, Vec::len);
            if all.len() == MOST_PARTS {
                return None;
            }
            all.push(Resource { kind: plain.into(), name, content });
        }
    }
    Some(all)
}

fn decompress(mut packed: &[u8], left: usize) -> Result<Vec<u8>, String> {
    let size = packed.get(5..13).map(|size| u64::from_le_bytes(size.try_into().expect("eight bytes")));
    if size.is_none_or(|size| size > left as u64) {
        return Err("it says an impossible size, or the add-in holds too much".into());
    }
    let mut out = Vec::new();
    let options = lzma_rs::decompress::Options { memlimit: Some(LIMIT), ..Default::default() };
    lzma_rs::lzma_decompress_with_options(&mut packed, &mut out, &options).map_err(|why| format!("it cannot be unpacked: {why:?}"))?;
    Ok(out)
}

/// The `#Strings` of a .NET assembly, and the place in them of its own file name.
fn dotnet<'a>(image: &Image<'a>) -> Option<(&'a [u8], usize)> {
    let metadata = image.at(u32_at(image.directory(14)?, 8)?)?;
    if u32_at(metadata, 0)? != 0x424a_5342 {
        return None;
    }
    let mut at = 16 + u32_at(metadata, 12)? as usize;
    let count = u16_at(metadata, at + 2)?;
    at += 4;
    let (mut tables, mut strings) = (None, None);
    for _ in 0..count {
        let (start, size) = (u32_at(metadata, at)? as usize, u32_at(metadata, at + 4)? as usize);
        let name = metadata.get(at + 8..)?.split(|byte| *byte == 0).next()?;
        at += 8 + (name.len() / 4 + 1) * 4;
        let stream = metadata.get(start..start.checked_add(size)?)?;
        match name {
            b"#~" => tables = Some(stream),
            b"#Strings" => strings = Some(stream),
            _ => {}
        }
    }
    let tables = tables?;
    let present = u64::from(u32_at(tables, 8)?) | u64::from(u32_at(tables, 12)?) << 32;
    // The first table has one row, the module: two bytes, then its name.
    let row = 24 + present.count_ones() as usize * 4 + 2;
    let name = if tables.get(6)? & 1 == 1 { u32_at(tables, row)? as usize } else { u16_at(tables, row)?.into() };
    Some((strings?, name))
}

/// The file name a .NET assembly was built as. The packed name has lost its small letters.
fn managed_name(content: &[u8]) -> Option<String> {
    let image = Image::read(content)?;
    let (strings, at) = dotnet(&image)?;
    let name = std::str::from_utf8(strings.get(at..)?.split(|byte| *byte == 0).next()?).ok()?;
    Some(name.to_owned()).filter(|name| name.to_ascii_lowercase().ends_with(".dll"))
}

fn names_in(content: &[u8]) -> Option<&[u8]> {
    dotnet(&Image::read(content)?).map(|(strings, _)| strings)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Native-only: Windows compatibility is for the programs on Linux.
    #[test]
    fn the_dna_file_names_files_and_takes_a_newer_dotnet() {
        let known = BTreeMap::from([("PROBE".to_owned(), "Probe.dll".to_owned()), ("LIB.DLL".to_owned(), "Lib.dll".to_owned())]);
        let dna = r#"<DnaLibrary Name="A = B" RollForward='LatestMinor' RuntimeFrameworkVersion="6.0.2">
  <ExternalLibrary Path="packed:PROBE" Pack="true" /><Reference Path = "bin\LIB.dll" /><Image Name="x" Path="other.png"/></DnaLibrary>"#;
        let now = for_this_host(dna, &known);
        assert_eq!(
            now,
            r#"<DnaLibrary Name="A = B" RollForward='LatestMajor' RuntimeFrameworkVersion="">
  <ExternalLibrary Path="Probe.dll" Pack="true" /><Reference Path = "Lib.dll" /><Image Name="x" Path="other.png"/></DnaLibrary>"#
        );
    }

    /// Native-only: Windows compatibility is for the programs on Linux.
    #[test]
    fn a_damaged_file_is_refused_and_not_followed() {
        let mut bytes = vec![0u8; 0x400];
        bytes[..2].copy_from_slice(b"MZ");
        assert!(Image::read(&bytes).is_none());
        bytes[0x3c..0x40].copy_from_slice(&0x80u32.to_le_bytes());
        bytes[0x80..0x84].copy_from_slice(b"PE\0\0");
        bytes[0x86] = 1;
        bytes[0x94] = 0xf0;
        bytes[0x98..0x9a].copy_from_slice(&0x20bu16.to_le_bytes());
        bytes[0x98 + 108] = 16;
        // The resources point at their own section, whose tree leads outside it.
        bytes[0x98 + 112 + 16..][..4].copy_from_slice(&0x1000u32.to_le_bytes());
        let section = 0x98 + 0xf0;
        bytes[section + 12..][..4].copy_from_slice(&0x1000u32.to_le_bytes());
        bytes[section + 16..][..4].copy_from_slice(&0x200u32.to_le_bytes());
        bytes[section + 20..][..4].copy_from_slice(&0x200u32.to_le_bytes());
        assert_eq!(resources(&Image::read(&bytes).unwrap()).unwrap().len(), 0);
        bytes[0x200 + 12] = 1;
        bytes[0x210..0x214].copy_from_slice(&0xffff_fff0u32.to_le_bytes());
        assert!(resources(&Image::read(&bytes).unwrap()).is_none());
        // A tree that leads back to itself ends too.
        bytes[0x210..0x214].copy_from_slice(&0x8000_0100u32.to_le_bytes());
        bytes[0x214..0x218].copy_from_slice(&0x8000_0000u32.to_le_bytes());
        assert!(resources(&Image::read(&bytes).unwrap()).is_none());
        assert!(decompress(&[0x5d, 0, 0, 1, 0, 255, 255, 255, 255, 255, 255, 255, 255, 0], LIMIT).is_err());
    }
}
