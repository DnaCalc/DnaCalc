//! Resolve the local resources of an explicitly selected Office add-in, then pass them to
//! the existing bounded JavaScript loader. The application owns the modules it publishes.

use calc_addin_host::{CallableTable, JsAddin, JsBackend};
use calc_macro_security::MacroSecurity;
use calc_office_js::manifest;
use std::collections::BTreeSet;
use std::fs;
use std::io::Read;
use std::path::{Component, Path, PathBuf};

#[derive(Default)]
pub(crate) struct OfficeAddins {
    manifests: BTreeSet<String>,
    scripts: Vec<JsAddin>,
    functions: CallableTable,
    pub(crate) loaded: Vec<LoadedOfficeAddin>,
}

pub(crate) struct LoadedOfficeAddin {
    pub(crate) path: String,
    pub(crate) functions: Vec<String>,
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
                let source = OfficeSource::open(Path::new(path))?;
                if let Some(manifest) = &source.manifest
                    && !addins.manifests.insert(manifest.id.to_ascii_lowercase())
                {
                    return Err(format!("duplicate Office add-in id {:?}", manifest.id));
                }
                let mut functions = Vec::new();
                source.load_scripts(|id, namespace, script, metadata| {
                    let addin =
                        calc_addin_host::load_js_addin(level, id, namespace, script, metadata)?;
                    addins.functions.add_from(addin.callables())?;
                    functions.extend(addin.callables().names().map(str::to_owned));
                    addins.scripts.push(addin);
                    Ok(())
                })?;
                addins.loaded.push(LoadedOfficeAddin {
                    path: path.clone(),
                    functions,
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

    pub(crate) fn has_functions(&self) -> bool {
        !self.scripts.is_empty()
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
                "expected an Office manifest (.xml or .json) or script (.js or .mjs)".into(),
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

pub(crate) fn asset(root: &Path, resource: &str) -> Result<PathBuf, String> {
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
