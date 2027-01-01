//! Visual Studio's Run button for an Excel-DNA project. Excel-DNA writes an entry for Excel into the project's
//! `Properties/launchSettings.json` when Visual Studio builds, and leaves other entries alone. DNA Calc's own entry goes
//! beside it, when the person asks for it in the Workshop. An Excel-DNA from after 1.10.0-preview6 writes that entry too,
//! the same one, where DNA Calc is installed (migration/exceldna-visual-studio). .github/workflows/visual-studio.yml tries it in Visual Studio.
#![cfg_attr(not(any(windows, feature = "window")), allow(dead_code))]

use calc_identity::places;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

const ENTRY: &str = "DNA Calc";
/// How many folders are looked through for project files: a solution has its projects one or two folders down.
const FOLDERS: usize = 200;

/// `has`, `lacks` or `older` for the Excel-DNA projects in this folder. `None` where there are none.
pub fn run_button(folder: &Path) -> Option<&'static str> {
    let projects = projects(folder);
    let newer: Vec<_> = projects.iter().filter(|project| project.newer).collect();
    if newer.is_empty() {
        return (!projects.is_empty()).then_some("older");
    }
    Some(if newer.iter().all(|project| has_entry(&project.settings())) { "has" } else { "lacks" })
}

/// Adds the entry to each Excel-DNA project in this folder that has none.
pub fn add_to_run_button(folder: &Path) -> Result<(), String> {
    let program = std::env::current_exe().map_err(|why| why.to_string())?;
    let program = named_program(&program, std::env::var_os("LOCALAPPDATA").map(PathBuf::from).as_deref());
    projects(folder).iter().filter(|project| project.newer).try_for_each(|project| project.add_entry(&program))
}

/// The program as the entry names it. The file is often shared with other people, each of whom has DNA Calc in a folder
/// of their own.
fn named_program(program: &Path, own: Option<&Path>) -> String {
    match own.and_then(|own| program.strip_prefix(own).ok()) {
        Some(rest) => format!(r"%LOCALAPPDATA%\{}", rest.display()),
        None => program.to_string_lossy().into_owned(),
    }
}

struct Project {
    file: PathBuf,
    /// The kind of project file that has a `launchSettings.json`.
    newer: bool,
}

/// The Excel-DNA projects in this folder and two below it.
fn projects(folder: &Path) -> Vec<Project> {
    let (mut found, mut next, mut left) = (Vec::new(), vec![(folder.to_owned(), 0)], FOLDERS);
    while let Some((folder, depth)) = next.pop() {
        let Some(less) = left.checked_sub(1) else { break };
        left = less;
        for entry in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
            let (path, name) = (entry.path(), entry.file_name().to_string_lossy().to_lowercase());
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                if depth < 2 && !name.starts_with('.') && !["bin", "obj", "packages", "node_modules"].contains(&&*name) {
                    next.push((path, depth + 1));
                }
            } else if [".csproj", ".vbproj", ".fsproj"].iter().any(|ending| name.ends_with(ending))
                && let Ok(text) = std::fs::read_to_string(&path)
                && text.to_lowercase().contains("exceldna.addin")
            {
                found.push(Project { file: path, newer: text.contains("Sdk=") || text.contains("<Sdk ") });
            }
        }
    }
    found.sort_by(|a, b| a.file.cmp(&b.file));
    found
}

fn has_entry(settings: &Path) -> bool {
    std::fs::read_to_string(settings).is_ok_and(|text| parsed(&text).is_ok_and(|value| value["profiles"].get(ENTRY).is_some()) && !names_old(&text))
}

/// A main folder of DNA Calc, as the file has it.
fn in_json(folder: &str) -> String {
    format!(r"\\Programs\\{folder}\\")
}

/// Whether DNA Calc's entry names the folder that DNA Calc was in before.
fn names_old(text: &str) -> bool {
    parsed(text).is_ok_and(|value| {
        let program = &value["profiles"][ENTRY]["executablePath"];
        program.as_str().is_some_and(|program| program.contains(&format!(r"\Programs\{}\", places::BEFORE)))
    })
}

fn parsed(text: &str) -> Result<Value, serde_json::Error> {
    serde_json::from_str(text.trim_start_matches('\u{feff}'))
}

impl Project {
    fn settings(&self) -> PathBuf {
        // Visual Basic calls the folder My Project.
        let folder = if self.file.extension().is_some_and(|kind| kind.eq_ignore_ascii_case("vbproj")) { "My Project" } else { "Properties" };
        self.file.with_file_name(folder).join("launchSettings.json")
    }

    fn add_entry(&self, program: &str) -> Result<(), String> {
        let file = self.settings();
        let text = match std::fs::read_to_string(&file) {
            Err(why) if why.kind() == std::io::ErrorKind::NotFound => String::new(),
            read => read.map_err(|why| format!("{}: {why}", file.display()))?,
        };
        if has_entry(&file) {
            return Ok(());
        }
        if names_old(&text) {
            return std::fs::write(&file, text.replace(&in_json(places::BEFORE), &in_json(places::MAIN))).map_err(|why| format!("{}: {why}", file.display()));
        }
        let entry = json!({
            "commandName": "Executable",
            "executablePath": program,
            "commandLineArgs": format!("--app --xll \"$(TargetDir){}\"", self.addin(&text)),
            "environmentVariables": { "DNACALC_DEBUGGING": "1" },
        });
        let text = with_entry(&text, &entry).ok_or_else(|| format!("DNA Calc can't read {}, so it changed nothing there.", file.display()))?;
        std::fs::create_dir_all(file.parent().expect("it is in a folder"))
            .and_then(|()| std::fs::write(&file, text))
            .map_err(|why| format!("{}: {why}", file.display()))
    }

    /// The file of the built add-in for a program of 64 bits. A project can give it another name than its own, which
    /// Excel-DNA's entry then has.
    fn addin(&self, settings: &str) -> String {
        let own = || format!("{}-AddIn64.xll", self.file.file_stem().unwrap_or_default().to_string_lossy());
        let excel = parsed(settings).ok().and_then(|value| {
            let line = value["profiles"]["Excel"]["commandLineArgs"].as_str()?;
            let name = line.split('"').find(|part| part.ends_with(".xll"))?.rsplit(['\\', '/']).next()?.strip_suffix(".xll")?.to_owned();
            Some(format!("{}64.xll", name.strip_suffix("64").unwrap_or(&name)))
        });
        excel.unwrap_or_else(own)
    }
}

/// The settings with DNA Calc's entry as the last one, so that a project without a choice still starts what it did. Every
/// other character stays. `None` for a text that isn't understood.
fn with_entry(text: &str, entry: &Value) -> Option<String> {
    let pretty = |value: &Value, before: &str| Some(serde_json::to_string_pretty(value).ok()?.replace('\n', &format!("\n{before}")));
    if text.trim_start_matches('\u{feff}').trim().is_empty() {
        return pretty(&json!({ "profiles": { ENTRY: entry } }), "").map(|text| text + "\n");
    }
    let mut wanted = parsed(text).ok()?;
    let whole = wanted.as_object_mut()?;
    let Some(profiles) = whole.get_mut("profiles") else {
        whole.insert("profiles".into(), json!({ ENTRY: entry }));
        return pretty(&wanted, "").map(|text| text + "\n");
    };
    let first = profiles.as_object()?.is_empty();
    profiles.as_object_mut()?.insert(ENTRY.into(), entry.clone());
    let line = if text.contains("\r\n") { "\r\n" } else { "\n" };
    // The word can also stand inside another entry: the right place is the one that gives what is wanted.
    text.match_indices("\"profiles\"").find_map(|(at, word)| {
        let open = at + word.len() + text[at + word.len()..].find('{')?;
        let mut inside = serde_json::Deserializer::from_str(&text[open..]).into_iter::<Value>();
        inside.next()?.ok()?;
        let close = open + inside.byte_offset() - 1;
        let end = text[..close].trim_end().len();
        let new = format!("{}{line}    \"{ENTRY}\": {}{line}  ", if first { "" } else { "," }, pretty(entry, "    ")?.replace('\n', line));
        let text = format!("{}{new}{}", &text[..end], &text[close..]);
        parsed(&text).is_ok_and(|value| value == wanted).then_some(text)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let folder = std::env::temp_dir().join(format!("dnacalc-studio-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&folder);
            std::fs::create_dir_all(&folder).unwrap();
            Self(folder)
        }

        fn file(&self, place: &str, text: &str) -> PathBuf {
            let file = self.0.join(place);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(&file, text).unwrap();
            file
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    const NEW: &str = r#"<Project Sdk="Microsoft.NET.Sdk"><ItemGroup><PackageReference Include="ExcelDna.AddIn" Version="1.9.0" /></ItemGroup></Project>"#;
    const EXCEL: &str = "{\r\n  \"profiles\": {\r\n    \"Excel\": {\r\n      \"commandName\": \"Executable\",\r\n      \"executablePath\": \"C:\\\\EXCEL.EXE\",\r\n      \"commandLineArgs\": \"/x \\\"Rates-AddIn.xll\\\"\"\r\n    }\r\n  }\r\n}";

    #[test]
    fn dna_calc_stands_beside_excel_and_nothing_else_changes() {
        let folder = Folder::new("beside");
        folder.file("Rates.sln", "");
        folder.file("src/Pricing/Pricing.csproj", NEW);
        folder.file("src/Tests/Tests.csproj", "<Project Sdk=\"Microsoft.NET.Sdk\" />");
        let settings = folder.file("src/Pricing/Properties/launchSettings.json", EXCEL);
        assert_eq!(run_button(&folder.0), Some("lacks"));
        add_to_run_button(&folder.0).unwrap();
        assert_eq!(run_button(&folder.0), Some("has"));
        let text = std::fs::read_to_string(&settings).unwrap();
        assert!(text.starts_with(EXCEL.split("\r\n  }\r\n}").next().unwrap()), "{text}");
        assert!(!text.replace("\r\n", "").contains('\n'), "the ends of the lines are as they were");
        let entry = &parsed(&text).unwrap()["profiles"][ENTRY];
        assert_eq!(entry["commandLineArgs"], r#"--app --xll "$(TargetDir)Rates-AddIn64.xll""#, "the name that Excel-DNA gave it");
        add_to_run_button(&folder.0).unwrap();
        assert_eq!(std::fs::read_to_string(&settings).unwrap(), text);
        assert!(!folder.0.join("src/Tests/Properties").exists());

        // DNA Calc moved since.
        let entry = |folder: &str| text.replace(&entry_path(&text), &format!(r"%LOCALAPPDATA%\\Programs\\{folder}\\dna-calc-desktop.exe"));
        std::fs::write(&settings, entry(places::BEFORE)).unwrap();
        assert_eq!(run_button(&folder.0), Some("lacks"));
        add_to_run_button(&folder.0).unwrap();
        assert_eq!(std::fs::read_to_string(&settings).unwrap(), entry(places::MAIN));
        assert_eq!(run_button(&folder.0), Some("has"));
    }

    /// The path in DNA Calc's entry, as the file has it.
    fn entry_path(text: &str) -> String {
        let path = parsed(text).unwrap()["profiles"][ENTRY]["executablePath"].to_string();
        path.trim_matches('"').to_owned()
    }

    #[test]
    fn a_project_that_was_never_built_gets_the_file() {
        let folder = Folder::new("new");
        folder.file("Hello.vbproj", NEW);
        add_to_run_button(&folder.0).unwrap();
        let text = std::fs::read_to_string(folder.0.join("My Project/launchSettings.json")).unwrap();
        assert!(parsed(&text).unwrap()["profiles"][ENTRY]["commandLineArgs"].as_str().unwrap().contains("Hello-AddIn64.xll"));
    }

    #[test]
    fn a_file_that_is_not_understood_stays_as_it_is() {
        let folder = Folder::new("odd");
        folder.file("Hello.csproj", NEW);
        for text in ["{ // mine\n \"profiles\": {} }", "{ \"profiles\": 3 }", "[]"] {
            let settings = folder.file("Properties/launchSettings.json", text);
            assert!(add_to_run_button(&folder.0).is_err());
            assert_eq!(std::fs::read_to_string(settings).unwrap(), text);
        }
    }

    #[test]
    fn the_entry_goes_into_the_right_place_of_an_unusual_file() {
        let entry = json!({ "commandName": "Executable" });
        for text in ["\u{feff}{\"a\": {\"profiles\": {\"x\": 1}}, \"profiles\": {}}", "{\"iisSettings\": {}}", " \n"] {
            let whole = parsed(&with_entry(text, &entry).unwrap()).unwrap();
            assert_eq!(whole["profiles"][ENTRY], entry);
            assert!(whole["a"].is_null() || whole["a"] == json!({ "profiles": { "x": 1 } }));
        }
    }

    #[test]
    fn an_older_project_is_told_apart() {
        let folder = Folder::new("older");
        folder.file("Old.csproj", "<Project ToolsVersion=\"15.0\"><Import Project=\"packages\\ExcelDna.AddIn.1.1.1\\build\\ExcelDna.AddIn.targets\" /></Project>");
        assert_eq!(run_button(&folder.0), Some("older"));
        assert_eq!(run_button(&Folder::new("none").0), None);
    }

    #[test]
    fn the_entry_names_the_program_for_everyone_who_has_the_project() {
        assert_eq!(named_program(Path::new("/own/Programs/dna-calc-desktop.exe"), Some(Path::new("/own"))), r"%LOCALAPPDATA%\Programs/dna-calc-desktop.exe");
        assert_eq!(named_program(Path::new("/other/dna-calc-desktop.exe"), Some(Path::new("/own"))), "/other/dna-calc-desktop.exe");
    }
}
