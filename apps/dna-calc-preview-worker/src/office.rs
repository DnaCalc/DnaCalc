//! Office Add-ins with JavaScript custom functions, from the `.zip` a person chose in the page. The archive
//! holds the add-in's manifest and the files it names, or one script with its metadata, `Tools.js` and
//! `Tools.json`, as `dnacalc --addin` takes them from a folder. Its task pane and the commands of its buttons run in
//! frames of the page (dc-o4g6m).

use calc_doc::{PackageLimits, archive_files};
use calc_host::{CallableTable, value::CalcValue};
use calc_js_host::{FunctionsMetadata, JsAddin, JsEngine, JsStreams};
use calc_office_js::manifest::{self, CommandAction};
use calc_skin_host::OfficePane;
use std::{collections::BTreeMap, rc::Rc};

/// Starts an engine for one add-in's script.
pub type Engine = fn() -> Box<dyn JsEngine>;

const LIMITS: PackageLimits = PackageLimits {
    max_package_bytes: 32 << 20,
    max_entries: 1_000,
    max_part_bytes: 32 << 20,
    max_expanded_bytes: 64 << 20,
    expansion_ratio_floor: 1 << 20,
    max_expansion_ratio: 200,
};

pub(crate) struct Loaded {
    id: String,
    scripts: Vec<JsAddin>,
    pages: Option<Pages>,
}

/// What a person can open or run of an add-in, by the label the Add-ins window shows.
struct Pages {
    title: String,
    files: Rc<BTreeMap<String, Vec<u8>>>,
    /// Label, page, and the function of the page that a command runs.
    open: Vec<(String, String, Option<String>)>,
}

/// What a load gives the workbooks and the person.
pub(crate) struct Gives {
    pub functions: Vec<String>,
    pub commands: Vec<String>,
    pub notes: Vec<String>,
}

/// The loaded Office Add-ins of one page.
#[derive(Default)]
pub struct OfficeAddins {
    pub(crate) engine: Option<Engine>,
    loaded: Vec<Loaded>,
    pub(crate) streams: Rc<JsStreams>,
}

impl OfficeAddins {
    pub(crate) fn add_to(&self, table: &mut CallableTable) {
        for script in self.loaded.iter().flat_map(|addin| &addin.scripts) {
            table.add_from(script.callables()).expect("a load that clashes is refused");
        }
    }

    /// Whether the add-in can reach the whole workbook, from a pane or a command. A file that cannot be read does
    /// not: loading it says why.
    pub(crate) fn has_pages(bytes: &[u8]) -> bool {
        Package::read(bytes).is_ok_and(|package| package.pages.is_some())
    }

    /// Run the add-in's scripts beside the functions of the add-ins already loaded.
    pub(crate) fn load(&mut self, id: &str, bytes: &[u8], mut functions: CallableTable) -> Result<Gives, String> {
        let engine = self.engine.ok_or("This page cannot run Office Add-ins.")?;
        let package = Package::read(bytes)?;
        let mut scripts = Vec::new();
        let mut names = Vec::new();
        for script in &package.scripts {
            let metadata = FunctionsMetadata::parse(&script.namespace, &script.metadata).map_err(|why| why.to_string())?;
            let addin = JsAddin::load_with_streams(engine(), &script.name, &script.source, &metadata, Rc::clone(&self.streams))
                .map_err(|why| why.to_string())?;
            crate::provider::join(&mut functions, addin.callables())?;
            names.extend(metadata.functions.iter().map(|spec| metadata.worksheet_name(spec)));
            scripts.push(addin);
        }
        let commands = package.pages.iter().flat_map(|pages| &pages.open).map(|(label, ..)| label.clone()).collect();
        self.loaded.push(Loaded { id: id.into(), scripts, pages: package.pages });
        Ok(Gives { functions: names, commands, notes: package.notes })
    }

    /// The pane or the command the person asked for.
    pub(crate) fn pane(&self, id: &str, label: &str) -> Option<OfficePane> {
        let pages = self.loaded.iter().find(|addin| addin.id == id)?.pages.as_ref()?;
        let (_, page, command) = pages.open.iter().find(|(known, ..)| known == label)?;
        Some(OfficePane {
            addin: id.into(),
            title: pages.title.clone(),
            files: pages.files.clone(),
            page: page.clone(),
            command: command.clone(),
        })
    }

    /// The results of the functions that returned a Promise, by the request that waits for each.
    pub(crate) fn take_settled(&self) -> Vec<(u64, CalcValue)> {
        self.loaded.iter().flat_map(|addin| &addin.scripts).flat_map(JsAddin::take_settled).collect()
    }

    /// Take the add-in out. The page publishes [`Self::add_to`] again and then drops what this returns.
    pub(crate) fn take(&mut self, id: &str) -> Option<Loaded> {
        let index = self.loaded.iter().position(|addin| addin.id == id)?;
        Some(self.loaded.remove(index))
    }
}

struct Script {
    /// The engine reads a name that ends in `.mjs` as a module.
    name: String,
    namespace: String,
    source: String,
    metadata: String,
}

struct Package {
    scripts: Vec<Script>,
    pages: Option<Pages>,
    notes: Vec<String>,
}

impl Package {
    fn read(bytes: &[u8]) -> Result<Self, String> {
        if !bytes.starts_with(b"PK") {
            return Err("Choose the add-in's .zip: its manifest together with the files the manifest names.".into());
        }
        let mut files: BTreeMap<String, Vec<u8>> = archive_files(bytes.to_vec(), &LIMITS)?.into_iter().collect();
        let mut package = Self::scripts(&files)?;
        if let Some(pages) = &mut package.pages {
            for (label, page, _) in &mut pages.open {
                if !files.contains_key(page) {
                    return Err(format!("{page} is not in the .zip."));
                }
                match page.rsplit_once('.').map(|(_, kind)| kind.to_ascii_lowercase()).as_deref() {
                    Some("html" | "htm") => {}
                    // A command can name a script alone, and a frame shows a page.
                    Some(kind @ ("js" | "mjs")) => {
                        let module = if kind == "mjs" { " type=\"module\"" } else { "" };
                        let script = page.rsplit('/').next().unwrap_or(page).replace('%', "%25").replace('"', "%22").replace('&', "&amp;");
                        let made = format!("{page}.html");
                        files.entry(made.clone())
                            .or_insert_with(|| format!("<!doctype html><script{module} src=\"{script}\"></script>").into_bytes());
                        *page = made;
                    }
                    _ => return Err(format!("{label} starts with {page}, which is neither a page nor a script.")),
                }
            }
            pages.files = Rc::new(files);
        }
        Ok(package)
    }

    fn scripts(files: &BTreeMap<String, Vec<u8>>) -> Result<Self, String> {
        let text = |name: &str| {
            let content = files.get(name).ok_or_else(|| format!("{name} is not in the .zip."))?;
            let text = std::str::from_utf8(content).map_err(|_| format!("{name} is not UTF-8 text."))?;
            Ok::<_, String>(text.trim_start_matches('\u{feff}').to_owned())
        };
        // Zipping a folder puts its name before every file's.
        let manifests: Vec<_> = files
            .keys()
            .filter(|name| {
                let (folder, file) = name.rsplit_once('/').unwrap_or(("", name));
                matches!(file.to_ascii_lowercase().as_str(), "manifest.xml" | "manifest.json") && !folder.contains('/')
            })
            .collect();
        match manifests[..] {
            [] => Self::script(files.keys(), text),
            [name] => Self::manifest(files, name, text),
            _ => Err("The .zip holds more than one manifest.".into()),
        }
    }

    fn manifest(files: &BTreeMap<String, Vec<u8>>, name: &str, text: impl Fn(&str) -> Result<String, String>) -> Result<Self, String> {
        let manifest = manifest::load(&text(name)?)?;
        if !manifest.runs_in_excel() {
            return Err("This add-in is not made for Excel.".into());
        }
        if manifest.custom_functions.is_empty() && manifest.task_pane_url.is_none() && manifest.commands.is_empty() {
            return Err("This add-in has no worksheet functions, no task pane and no buttons.".into());
        }
        let folder = name.rsplit_once('/').map_or("", |(folder, _)| folder);
        let scripts = manifest
            .custom_functions
            .iter()
            .map(|functions| {
                let source = resource(files, folder, &functions.script_url)?;
                Ok(Script {
                    namespace: functions.namespace.clone().ok_or("The add-in's functions need a namespace.")?,
                    metadata: text(&resource(files, folder, &functions.metadata_url)?)?,
                    source: text(&source)?,
                    name: source,
                })
            })
            .collect::<Result<_, String>>()?;
        let mut notes = Vec::new();
        let mut open = Vec::new();
        for command in &manifest.commands {
            let (page, function) = match &command.action {
                CommandAction::ShowTaskpane { url } => (url, None),
                CommandAction::ExecuteFunction { name, url } => {
                    (url.as_ref().ok_or_else(|| format!("{} names no file with its function.", command.label))?, Some(name.clone()))
                }
            };
            open.push((command.label.clone(), resource(files, folder, page)?, function));
        }
        if let Some(page) = &manifest.task_pane_url {
            let page = resource(files, folder, page)?;
            if !open.iter().any(|(_, shown, function)| *shown == page && function.is_none()) {
                open.push((if manifest.on_sheet { "Show Add-in" } else { "Show Task Pane" }.into(), page, None));
            }
        }
        if manifest.shared_runtime && !manifest.custom_functions.is_empty() {
            notes.push("Its functions and its task pane run apart here, so they do not share what they keep in memory.".into());
        }
        if manifest.on_sheet {
            notes.push("It is made to sit on the sheet, and is shown beside it here.".into());
        }
        let pages = (!open.is_empty()).then(|| Pages { title: manifest.name.clone(), files: Rc::default(), open });
        Ok(Self { scripts, pages, notes })
    }

    /// A script with its metadata beside it, `Tools.js` and `Tools.json`: its name is the namespace.
    fn script<'a>(
        names: impl Iterator<Item = &'a String>,
        text: impl Fn(&str) -> Result<String, String>,
    ) -> Result<Self, String> {
        let scripts: Vec<_> = names.filter(|name| name.ends_with(".js") || name.ends_with(".mjs")).collect();
        let [name] = scripts[..] else {
            return Err("The .zip needs the add-in's manifest.xml or manifest.json, or one script with its .json file.".into());
        };
        let stem = name.rsplit_once('.').map_or(name.as_str(), |(stem, _)| stem);
        let script = Script {
            namespace: stem.rsplit('/').next().unwrap_or(stem).into(),
            metadata: text(&format!("{stem}.json"))?,
            source: text(name)?,
            name: name.clone(),
        };
        Ok(Self { scripts: vec![script], pages: None, notes: Vec::new() })
    }
}

/// The archive's name of a file the manifest names. A published add-in names its files by their web addresses. Such a
/// file is taken from the .zip, by as much of the end of its address as the .zip has, and never from the web.
fn resource(files: &BTreeMap<String, Vec<u8>>, folder: &str, url: &str) -> Result<String, String> {
    let within = |path: &str| if folder.is_empty() { path.to_owned() } else { format!("{folder}/{path}") };
    let web = url.strip_prefix("https://").or_else(|| url.strip_prefix("http://"));
    if let Some((_, path)) = web.and_then(|web| web.split(['?', '#']).next()).and_then(|web| web.split_once('/')) {
        let ends = std::iter::successors(Some(path), |path| path.split_once('/').map(|(_, rest)| rest));
        return ends.map(within).find(|name| files.contains_key(name)).ok_or_else(|| format!("The .zip doesn't hold {url}."));
    }
    let path = url.strip_prefix("./").unwrap_or(url);
    if path.is_empty() || path.contains([':', '\\', '?', '#']) || path.split('/').any(|part| matches!(part, "" | "." | "..")) {
        return Err(format!("The manifest must name files in the .zip, relative to itself, and it names {url:?}."));
    }
    Ok(within(path))
}
