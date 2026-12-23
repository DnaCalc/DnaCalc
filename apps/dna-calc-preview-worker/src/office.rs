//! Office Add-ins with JavaScript custom functions, from the `.zip` a person chose in the page. The archive
//! holds the add-in's manifest and the files it names, or one script with its metadata, `Tools.js` and
//! `Tools.json`, as `dnacalc --addin` takes them from a folder.

use calc_doc::{PackageLimits, archive_files};
use calc_host::{CallableTable, value::CalcValue};
use calc_js_host::{FunctionsMetadata, JsAddin, JsEngine, JsStreams};
use calc_office_js::manifest;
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

    /// Run the add-in's scripts beside the functions of the add-ins already loaded. Returns its functions'
    /// names, and what of it a page does not show.
    pub(crate) fn load(&mut self, id: &str, bytes: &[u8], mut functions: CallableTable) -> Result<(Vec<String>, Vec<String>), String> {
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
        self.loaded.push(Loaded { id: id.into(), scripts });
        Ok((names, package.notes))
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
    notes: Vec<String>,
}

impl Package {
    fn read(bytes: &[u8]) -> Result<Self, String> {
        if !bytes.starts_with(b"PK") {
            return Err("Choose the add-in's .zip: its manifest together with the files the manifest names.".into());
        }
        let files: BTreeMap<String, Vec<u8>> = archive_files(bytes.to_vec(), &LIMITS)?.into_iter().collect();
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
            [name] => Self::manifest(name, text),
            _ => Err("The .zip holds more than one manifest.".into()),
        }
    }

    fn manifest(name: &str, text: impl Fn(&str) -> Result<String, String>) -> Result<Self, String> {
        let manifest = manifest::load(&text(name)?)?;
        if !manifest.runs_in_excel() {
            return Err("This add-in is not made for Excel.".into());
        }
        if manifest.custom_functions.is_empty() {
            return Err("This add-in has no worksheet functions, and a page cannot show its task pane or buttons yet.".into());
        }
        let folder = name.rsplit_once('/').map_or("", |(folder, _)| folder);
        let scripts = manifest
            .custom_functions
            .iter()
            .map(|functions| {
                let source = resource(folder, &functions.script_url)?;
                Ok(Script {
                    namespace: functions.namespace.clone().ok_or("The add-in's functions need a namespace.")?,
                    metadata: text(&resource(folder, &functions.metadata_url)?)?,
                    source: text(&source)?,
                    name: source,
                })
            })
            .collect::<Result<_, String>>()?;
        let mut notes = Vec::new();
        if manifest.task_pane_url.is_some() || !manifest.commands.is_empty() {
            notes.push("Its task pane and buttons are not shown in a page yet.".into());
        }
        Ok(Self { scripts, notes })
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
        Ok(Self { scripts: vec![script], notes: Vec::new() })
    }
}

/// The archive's name of a file the manifest names.
fn resource(folder: &str, url: &str) -> Result<String, String> {
    let path = url.strip_prefix("./").unwrap_or(url);
    if path.is_empty() || path.contains([':', '\\', '?', '#']) || path.split('/').any(|part| matches!(part, "" | "." | "..")) {
        return Err(format!("The manifest must name files in the .zip, relative to itself, and it names {url:?}."));
    }
    Ok(if folder.is_empty() { path.into() } else { format!("{folder}/{path}") })
}
