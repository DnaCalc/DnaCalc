//! Resolve the local resources of an explicitly selected Office add-in, then pass them to
//! the existing bounded JavaScript loader. The application owns the modules it publishes.

use calc_addin_host::{CallableTable, JsAddin, JsBackend};
use calc_macro_security::MacroSecurity;
use calc_office_js::manifest;
use std::collections::BTreeSet;
use std::fs;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

#[derive(Default)]
pub(crate) struct OfficeAddins {
    manifests: BTreeSet<String>,
    scripts: Vec<JsAddin>,
    functions: CallableTable,
    pub(crate) loaded: Vec<LoadedOfficeAddin>,
    /// The folders of the add-ins that came as a .zip, for as long as the program uses them.
    unpacked: Vec<Unpacked>,
}

/// The files of an add-in's .zip in a folder of their own, which goes with this value.
struct Unpacked(PathBuf);

impl Drop for Unpacked {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

impl Unpacked {
    /// Unpacks the .zip, and gives the file in it to open as the add-in.
    fn of(path: &Path) -> Result<(Self, PathBuf), String> {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let files = calc_skin_host::OfficeAddins::archive(&read_asset(path)?)?;
        let folder = std::env::temp_dir().join(format!("dnacalc-addin-{}-{}", std::process::id(), COUNT.fetch_add(1, Ordering::Relaxed)));
        // A folder that is there already is somebody else's.
        fs::create_dir(&folder).map_err(|error| format!("cannot unpack into {}: {error}", folder.display()))?;
        let unpacked = Self(folder);
        for (name, content) in &files {
            if !Path::new(name).components().all(|piece| matches!(piece, Component::Normal(_))) || name.contains('\\') {
                return Err(format!("the .zip names a file outside itself: {name:?}"));
            }
            let place = unpacked.0.join(name);
            fs::create_dir_all(place.parent().unwrap_or(&unpacked.0)).and_then(|()| fs::write(&place, content))
                .map_err(|error| format!("cannot unpack {name}: {error}"))?;
        }
        let named = |wanted: &[&str]| files.keys().filter(|name| wanted.contains(&name.rsplit('/').next().unwrap_or(name))).cloned().collect::<Vec<_>>();
        let mut chosen = named(&["manifest.xml", "manifest.json"]);
        if chosen.is_empty() {
            chosen = files.keys().filter(|name| {
                name.rsplit_once('.').is_some_and(|(stem, kind)| kind.eq_ignore_ascii_case("xml")
                    || matches!(kind, "js" | "mjs") && files.contains_key(&format!("{stem}.json")))
            }).cloned().collect();
        }
        let [name] = chosen.as_slice() else {
            return Err(if chosen.is_empty() {
                "the .zip needs the add-in's manifest.xml or manifest.json, or one script with its .json file".into()
            } else {
                format!("the .zip holds more than one add-in: {}", chosen.join(", "))
            });
        };
        let place = unpacked.0.join(name);
        Ok((unpacked, place))
    }
}

pub(crate) struct LoadedOfficeAddin {
    pub(crate) path: String,
    pub(crate) root: PathBuf,
    pub(crate) manifest: Option<manifest::AddinManifest>,
}

impl OfficeAddins {
    pub(crate) fn load(paths: &[String], level: MacroSecurity) -> Result<Self, String> {
        let mut addins = Self::default();
        if paths.is_empty() {
            return Ok(addins);
        }
        JsBackend::QuickJs.admit(level)?;
        for path in paths {
            let mut load = || {
                let zip = Path::new(path).extension().is_some_and(|kind| kind.eq_ignore_ascii_case("zip"));
                let source = if zip {
                    let (unpacked, place) = Unpacked::of(Path::new(path))?;
                    addins.unpacked.push(unpacked);
                    OfficeSource::open(&place)?
                } else {
                    OfficeSource::open(Path::new(path))?
                };
                if let Some(manifest) = &source.manifest
                    && !addins.manifests.insert(manifest.id.to_ascii_lowercase())
                {
                    return Err(format!("duplicate Office add-in id {:?}", manifest.id));
                }
                source.load_scripts(|id, namespace, script, metadata| {
                    let addin =
                        calc_addin_host::load_js_addin(level, id, namespace, script, metadata)?;
                    addins.functions.add_from(addin.callables())?;
                    addins.scripts.push(addin);
                    Ok(())
                })?;
                addins.loaded.push(LoadedOfficeAddin {
                    path: path.clone(),
                    root: source.root,
                    manifest: source.manifest,
                });
                Ok(())
            };
            load().map_err(|reason| format!("add-in {path}: {reason}"))?;
        }
        Ok(addins)
    }

    pub(crate) fn functions(&self) -> &CallableTable {
        &self.functions
    }

    pub(crate) fn holds_manifest(&self, id: &str) -> bool {
        self.manifests.contains(&id.to_ascii_lowercase())
    }
}

/// The selected resources, independent of the owner that installs the callables.
pub(crate) struct OfficeSource {
    pub(crate) manifest: Option<manifest::AddinManifest>,
    root: PathBuf,
    scripts: Vec<Script>,
}

struct Script {
    namespace: String,
    source: PathBuf,
    metadata: PathBuf,
}

impl OfficeSource {
    pub(crate) fn open(path: &Path) -> Result<Self, String> {
        let extension = path
            .extension()
            .and_then(|v| v.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        if !matches!(extension.as_str(), "js" | "mjs" | "xml" | "json") {
            return Err(
                "expected an Office add-in's .zip, its manifest (.xml or .json) or a script (.js or .mjs)".into(),
            );
        }
        let selected = fs::canonicalize(path).map_err(|error| error.to_string())?;
        let root = selected.parent().ok_or("the add-in needs a directory")?;
        if matches!(extension.as_str(), "js" | "mjs") {
            let namespace = path
                .file_stem()
                .and_then(|v| v.to_str())
                .ok_or("script needs a filename")?;
            let metadata = asset(root, &format!("{namespace}.json"))?;
            return Ok(Self {
                manifest: None,
                root: root.into(),
                scripts: vec![Script {
                    namespace: namespace.into(),
                    source: selected,
                    metadata,
                }],
            });
        }

        let manifest = manifest::load(&text(&selected)?)?;
        if !manifest.runs_in_excel() {
            return Err("the manifest does not target Excel".into());
        }
        if manifest.custom_functions.is_empty()
            && manifest.task_pane_url.is_none()
            && manifest.commands.is_empty()
        {
            return Err("the manifest has no custom functions, task pane or commands".into());
        }
        let scripts = manifest
            .custom_functions
            .iter()
            .map(|functions| {
                let namespace = functions
                    .namespace
                    .clone()
                    .ok_or("custom functions need a namespace")?;
                Ok(Script {
                    namespace,
                    source: asset(root, &functions.script_url)?,
                    metadata: asset(root, &functions.metadata_url)?,
                })
            })
            .collect::<Result<_, String>>()?;
        Ok(Self {
            manifest: Some(manifest),
            root: root.into(),
            scripts,
        })
    }

    pub(crate) fn load_scripts(
        &self,
        mut register: impl FnMut(&str, &str, &str, &str) -> Result<(), String>,
    ) -> Result<(), String> {
        for script in &self.scripts {
            let id = script.source.to_str().ok_or("script path is not UTF-8")?;
            register(
                id,
                &script.namespace,
                &text(&script.source)?,
                &text(&script.metadata)?,
            )?;
        }
        Ok(())
    }
}

/// A file of the add-in. A manifest made for Excel names its files by web addresses: such a file is found by as much of
/// the end of its address as the folder has, as the Add-ins window finds it in a .zip, and never fetched.
pub(crate) fn asset(root: &Path, resource: &str) -> Result<PathBuf, String> {
    let web = resource.strip_prefix("https://").or_else(|| resource.strip_prefix("http://"));
    if let Some((_, path)) = web.and_then(|web| web.split(['?', '#']).next()).and_then(|web| web.split_once('/')) {
        return std::iter::successors(Some(path), |path| path.split_once('/').map(|(_, rest)| rest))
            .find_map(|end| asset(root, end).ok())
            .ok_or_else(|| format!("{resource} is not beside the manifest: put its file there"));
    }
    let path = Path::new(resource);
    if resource.is_empty()
        || resource.contains([':', '\\', '?', '#'])
        || path
            .components()
            .any(|piece| !matches!(piece, Component::Normal(_) | Component::CurDir))
    {
        return Err(format!(
            "use a local resource path relative to the add-in: {resource:?}"
        ));
    }
    let resolved = fs::canonicalize(root.join(path))
        .map_err(|error| format!("cannot read resource {resource:?}: {error}"))?;
    if !resolved.starts_with(root) {
        return Err(format!(
            "resource {resource:?} is outside the add-in directory"
        ));
    }
    Ok(resolved)
}

pub(crate) fn read_asset(path: &Path) -> Result<Vec<u8>, String> {
    let read = || -> std::io::Result<Vec<u8>> {
        if !fs::metadata(path)?.is_file() {
            return Err(std::io::Error::other("expected a regular file"));
        }
        let limit = 32 * 1024 * 1024;
        let mut content = Vec::new();
        fs::File::open(path)?
            .take(limit + 1)
            .read_to_end(&mut content)?;
        if content.len() as u64 > limit {
            return Err(std::io::Error::other("add-in file exceeds 32 MiB"));
        }
        Ok(content)
    };
    read().map_err(|error| format!("cannot read {}: {error}", path.display()))
}

fn text(path: &Path) -> Result<String, String> {
    String::from_utf8(read_asset(path)?)
        .map_err(|error| format!("cannot read {}: {error}", path.display()))
}
