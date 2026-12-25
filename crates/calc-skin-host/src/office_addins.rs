//! Office Add-ins with JavaScript custom functions, for the browser's worker and the desktop program: the `.zip` a
//! person chose, or the files of an add-in's folder. They are the add-in's manifest and the files it names, or one
//! script with its metadata, `Tools.js` and `Tools.json`, as `dnacalc --addin` takes them. Its task pane and the
//! commands of its buttons run in frames of the page (dc-o4g6m).

use calc_doc::{PackageLimits, archive_files};
use calc_host::{CallableTable, value::CalcValue};
use calc_js_host::{FunctionsMetadata, JsAddin, JsEngine, JsStreams};
use base64::Engine as _;
use calc_office_js::manifest::{self, Command, CommandAction, Place};
use calc_skin::{ActionToken, ContributedControl, SurfaceValue};
use crate::{OfficePane, SkinHost};
use std::{collections::BTreeMap, rc::Rc};

/// Starts an engine for one add-in's script.
pub type OfficeEngine = fn() -> Box<dyn JsEngine>;

const LIMITS: PackageLimits = PackageLimits {
    max_package_bytes: 32 << 20,
    max_entries: 1_000,
    max_part_bytes: 32 << 20,
    max_expanded_bytes: 64 << 20,
    expansion_ratio_floor: 1 << 20,
    max_expansion_ratio: 200,
};

/// One loaded add-in, whose scripts end when it is dropped.
pub struct LoadedOfficeAddin {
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
    ribbon: Vec<ContributedControl>,
}

/// What a load gives the workbooks and the person.
pub struct OfficeGives {
    pub functions: Vec<String>,
    pub commands: Vec<String>,
    /// Its buttons, for [`crate::AddinDesk::set_ribbon`]. A press names the command.
    pub ribbon: Vec<ContributedControl>,
    pub notes: Vec<String>,
}

/// The loaded Office Add-ins of one program.
#[derive(Default)]
pub struct OfficeAddins {
    pub engine: Option<OfficeEngine>,
    loaded: Vec<LoadedOfficeAddin>,
    /// The streaming functions that run. Each workbook reads them through its RTD connector.
    pub streams: Rc<JsStreams>,
}

impl OfficeAddins {
    /// The add-ins of a program whose scripts run on `engine`.
    pub fn on(engine: OfficeEngine) -> Self {
        Self { engine: Some(engine), ..Self::default() }
    }

    pub fn is_empty(&self) -> bool {
        self.loaded.is_empty()
    }

    pub fn add_to(&self, table: &mut CallableTable) {
        for script in self.loaded.iter().flat_map(|addin| &addin.scripts) {
            table.add_from(script.callables()).expect("a load that clashes is refused");
        }
    }

    /// Whether the add-in can reach the whole workbook, from a pane or a command. A file that cannot be read does
    /// not: loading it says why.
    pub fn has_pages(bytes: &[u8]) -> bool {
        Package::read(bytes).is_ok_and(|package| package.pages.is_some())
    }

    /// Run the add-in's scripts beside the functions of the add-ins already loaded.
    pub fn load(&mut self, id: &str, bytes: &[u8], functions: CallableTable) -> Result<OfficeGives, String> {
        self.load_package(id, Package::read(bytes)?, functions)
    }

    /// As [`Self::load`], from the files of an add-in's folder by their paths in it, with `/` between folders.
    pub fn load_files(&mut self, id: &str, files: BTreeMap<String, Vec<u8>>, functions: CallableTable) -> Result<OfficeGives, String> {
        self.load_package(id, Package::of(files)?, functions)
    }

    /// The files of an add-in's `.zip`, for [`Self::load_files`].
    pub fn archive(bytes: &[u8]) -> Result<BTreeMap<String, Vec<u8>>, String> {
        if !bytes.starts_with(b"PK") {
            return Err("Choose the add-in's .zip: its manifest together with the files the manifest names.".into());
        }
        Ok(archive_files(bytes.to_vec(), &LIMITS)?.into_iter().collect())
    }

    fn load_package(&mut self, id: &str, package: Package, mut functions: CallableTable) -> Result<OfficeGives, String> {
        let engine = self.engine.ok_or("This page cannot run Office Add-ins.")?;
        let mut scripts = Vec::new();
        let mut names = Vec::new();
        for script in &package.scripts {
            let metadata = FunctionsMetadata::parse(&script.namespace, &script.metadata).map_err(|why| why.to_string())?;
            let addin = JsAddin::load_with_streams(engine(), &script.name, &script.source, &metadata, Rc::clone(&self.streams))
                .map_err(|why| why.to_string())?;
            join_functions(&mut functions, addin.callables())?;
            names.extend(metadata.functions.iter().map(|spec| metadata.worksheet_name(spec)));
            scripts.push(addin);
        }
        let commands = package.pages.iter().flat_map(|pages| &pages.open).map(|(label, ..)| label.clone()).collect();
        let ribbon = package.pages.as_ref().map(|pages| pages.ribbon.clone()).unwrap_or_default();
        self.loaded.push(LoadedOfficeAddin { id: id.into(), scripts, pages: package.pages });
        Ok(OfficeGives { functions: names, commands, ribbon, notes: package.notes })
    }

    /// The pane or the command the person asked for.
    pub fn pane(&self, id: &str, label: &str) -> Option<OfficePane> {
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

    /// Hand `host` what asynchronous functions have answered since, and `also`, what other add-ins have. Returns
    /// whether the workbook has something to calculate with it. A result whose formula no longer waits is dropped.
    /// So is one of several values that a streaming function gave since, but the last.
    pub fn deliver(&self, host: &SkinHost, also: Vec<(u64, CalcValue)>) -> bool {
        let mut settled = self.take_settled();
        settled.extend(also);
        if settled.is_empty() && !self.streams.has_news() {
            return false;
        }
        let full = host.with_session(calc_skin::SelectionCause::Open, |session| session.host().calculates_everything());
        let news = self.streams.take_news(full);
        settled.extend(news.answers);
        if settled.is_empty() && news.updates.is_empty() {
            return false;
        }
        host.with_session(calc_skin::SelectionCause::Open, |session| {
            for (request, value) in settled {
                if let Some(token) = session.host().pending_async().into_iter().find(|token| token.request == request) {
                    session.complete_async(&token, value);
                }
            }
            for (topic, lease, sequence, value) in news.updates {
                session.update_rtd(topic, lease, sequence, value);
            }
        });
        host.has_pending_calculation()
    }

    /// End the streaming functions whose values no formula of `host` reads any more, once nothing calculates.
    pub fn release_streams(&self, host: &SkinHost) {
        if self.streams.is_empty() || host.has_pending_calculation() || host.state.borrow().runtime.macro_waits() {
            return;
        }
        host.with_session(calc_skin::SelectionCause::Open, |session| {
            // A formula may have read a stream and wait for another function before it shows anything.
            if !session.host().pending_async().is_empty() {
                return;
            }
            for (topic, lease) in self.streams.release(|topic, lease| session.host().reads_rtd_topic(topic, lease)) {
                session.retire_rtd(topic, lease);
            }
        });
    }

    /// The results of the functions that returned a Promise, by the request that waits for each.
    fn take_settled(&self) -> Vec<(u64, CalcValue)> {
        self.loaded.iter().flat_map(|addin| &addin.scripts).flat_map(JsAddin::take_settled).collect()
    }

    /// Take the add-in out. The page publishes [`Self::add_to`] again and then drops what this returns.
    pub fn take(&mut self, id: &str) -> Option<LoadedOfficeAddin> {
        let index = self.loaded.iter().position(|addin| addin.id == id)?;
        Some(self.loaded.remove(index))
    }
}

/// Add one add-in's functions to `functions`.
pub fn join_functions(functions: &mut CallableTable, own: &CallableTable) -> Result<(), String> {
    functions.add_from(own).map_err(|why| format!("Another add-in already has a function of the same name ({why})"))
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
        Self::of(OfficeAddins::archive(bytes)?)
    }

    fn of(mut files: BTreeMap<String, Vec<u8>>) -> Result<Self, String> {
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
        let pages = (!open.is_empty()).then(|| Pages { title: manifest.name.clone(), files: Rc::default(), open, ribbon: ribbon(&manifest.commands, files, folder) });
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

/// The tabs with the add-in's buttons. A picture that the .zip lacks is left out: the button works without it.
fn ribbon(commands: &[Command], files: &BTreeMap<String, Vec<u8>>, folder: &str) -> Vec<ContributedControl> {
    fn held<'a>(within: &'a mut Vec<ContributedControl>, kind: &str, place: &Place) -> &'a mut ContributedControl {
        let at = within.iter().position(|one| one.kind == kind && one.id == place.id).unwrap_or_else(|| {
            // A tab without a label is the program's own, and a group is always the add-in's.
            let name = if kind == "tab" && place.label.is_empty() { ("idMso", &place.id) } else { ("label", &place.label) };
            within.push(ContributedControl {
                id: place.id.clone(),
                kind: kind.into(),
                props: [(name.0.to_owned(), SurfaceValue::Text(name.1.clone()))].into(),
                action: None,
                children: Vec::new(),
            });
            within.len() - 1
        });
        &mut within[at]
    }
    let picture = |url: &String| {
        let name = resource(files, folder, url).ok()?;
        let kind = match name.rsplit_once('.')?.1.to_ascii_lowercase().as_str() {
            "png" => "png",
            "jpg" | "jpeg" => "jpeg",
            "gif" => "gif",
            "svg" => "svg+xml",
            _ => return None,
        };
        let bytes = files.get(&name)?;
        Some(format!("data:image/{kind};base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes)))
    };
    let mut tabs = Vec::new();
    for command in commands {
        let Some(on) = &command.on_ribbon else { continue };
        let group = held(&mut held(&mut tabs, "tab", &on.tab).children, "group", &on.group);
        let mut props = BTreeMap::from([("label".to_owned(), SurfaceValue::Text(command.label.clone()))]);
        let mut say = |name: &str, text: Option<String>| {
            if let Some(text) = text.filter(|text| !text.is_empty()) {
                props.insert(name.to_owned(), SurfaceValue::Text(text));
            }
        };
        let [title, tip] = on.tip.clone();
        say("screentip", Some(title));
        say("supertip", Some(tip));
        say("image", on.icon.as_ref().and_then(picture));
        say("size", on.menu.is_none().then(|| "large".to_owned()));
        let button = ContributedControl {
            id: command.id.clone(),
            kind: "button".into(),
            props,
            action: Some(ActionToken(command.label.clone())),
            children: Vec::new(),
        };
        let siblings = match &on.menu {
            Some(menu) => {
                let menu = held(&mut group.children, "menu", menu);
                menu.props.insert("size".into(), SurfaceValue::Text("large".into()));
                &mut menu.children
            }
            None => &mut group.children,
        };
        siblings.push(button);
    }
    tabs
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
