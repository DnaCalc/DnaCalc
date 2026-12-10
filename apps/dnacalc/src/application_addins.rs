//! Application add-ins and their registry on the workbook's owner thread.

use crate::office_addins::OfficeAddins;
use calc_addin_host::{CallableTable, Document};
use calc_macro_security::MacroSecurity;
use dna_calc_protocol::{AddinList, LoadedAddin};
use std::path::Path;

pub(crate) struct ApplicationAddins {
    pub(crate) office: OfficeAddins,
    #[cfg(target_os = "linux")]
    native: Option<calc_addin_host::AddinHost>,
    functions: CallableTable,
    level: MacroSecurity,
}

fn native_path(path: &str) -> bool {
    let name = Path::new(path)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    name.ends_with(".xll") || name.ends_with(".so") || name.contains(".so.")
}

fn admit_native(level: MacroSecurity) -> Result<(), String> {
    if level != MacroSecurity::Unguarded {
        return Err(format!(
            "the macro level is {}; native add-ins require unguarded",
            level.key()
        ));
    }
    if !cfg!(target_os = "linux") {
        return Err("recompiled native add-ins in dnacalc require Linux".into());
    }
    Ok(())
}

impl ApplicationAddins {
    pub(crate) fn admit(paths: &[String], level: MacroSecurity) -> Result<(), String> {
        if paths.iter().any(|path| native_path(path)) {
            admit_native(level)?;
        }
        if paths.iter().any(|path| !native_path(path)) {
            calc_addin_host::JsBackend::QuickJs.admit(level)?;
        }
        Ok(())
    }

    pub(crate) fn load(
        paths: &[String],
        level: MacroSecurity,
        document: &Document<'_>,
    ) -> Result<Self, String> {
        Self::admit(paths, level)?;
        let (native, office): (Vec<_>, Vec<_>) =
            paths.iter().cloned().partition(|path| native_path(path));
        let office = OfficeAddins::load(&office, level)?;
        let functions = office.functions().clone();
        let mut addins = Self {
            office,
            #[cfg(target_os = "linux")]
            native: None,
            functions,
            level,
        };
        for path in native {
            addins.load_native(Path::new(&path), document)?;
        }
        Ok(addins)
    }

    pub(crate) fn functions(&self) -> &CallableTable {
        &self.functions
    }

    pub(crate) fn has_functions(&self) -> bool {
        self.functions.names().next().is_some()
    }

    pub(crate) fn native_enabled(&self) -> bool {
        cfg!(target_os = "linux") && self.level == MacroSecurity::Unguarded
    }

    pub(crate) fn load_native(
        &mut self,
        path: &Path,
        document: &Document<'_>,
    ) -> Result<(), String> {
        admit_native(self.level)?;
        #[cfg(target_os = "linux")]
        {
            use std::{fs, io::Read};

            let real =
                fs::canonicalize(path).map_err(|error| format!("{}: {error}", path.display()))?;
            if !real.is_file() {
                return Err(format!(
                    "{}: expected a regular add-in file",
                    path.display()
                ));
            }
            let mut magic = [0; 4];
            fs::File::open(&real)
                .and_then(|mut file| file.read_exact(&mut magic))
                .map_err(|error| format!("{}: {error}", path.display()))?;
            if &magic[..2] == b"MZ" {
                return Err(format!(
                    "{} is a Windows add-in and must be rebuilt for Linux",
                    path.display()
                ));
            }
            if &magic != b"\x7fELF" {
                return Err(format!(
                    "{} is not a Linux ELF shared library",
                    path.display()
                ));
            }
            let host = match &mut self.native {
                Some(host) => host,
                slot @ None => slot.insert(calc_addin_host::AddinHost::new(document)?),
            };
            host.load(&real)?;
            let mut functions = self.office.functions().clone();
            if let Err(reason) = host
                .callables_for_policy(self.level)
                .and_then(|native| functions.add_from(&native))
            {
                return match host.unload(&real) {
                    Ok(()) => Err(reason),
                    Err(unload) => Err(format!(
                        "{reason}; unloading {} also failed: {unload}",
                        path.display()
                    )),
                };
            }
            self.functions = functions;
        }
        #[cfg(not(target_os = "linux"))]
        let _ = (path, document);
        Ok(())
    }

    pub(crate) fn unload_native(&mut self, path: &Path) -> Result<(), String> {
        admit_native(self.level)?;
        #[cfg(target_os = "linux")]
        {
            let host = self.native.as_mut().ok_or("no native add-ins are loaded")?;
            let outcome = host.unload(path);
            let mut functions = self.office.functions().clone();
            functions.add_from(&host.callables_for_policy(self.level)?)?;
            self.functions = functions;
            outcome?;
        }
        #[cfg(not(target_os = "linux"))]
        let _ = path;
        Ok(())
    }

    pub(crate) fn list(&self) -> AddinList {
        let loaded = self.office.loaded.iter().map(|addin| LoadedAddin {
            path: addin.path.clone(),
            kind: if addin
                .manifest
                .as_ref()
                .is_some_and(|manifest| manifest.task_pane_url.is_some())
            {
                "office-js-pane".into()
            } else {
                "office-js".into()
            },
            functions: addin.functions.clone(),
            notes: Vec::new(),
        });
        #[cfg(target_os = "linux")]
        let loaded = loaded.chain(self.native.iter().flat_map(|host| {
            host.xll_functions()
                .into_iter()
                .map(|(path, functions)| LoadedAddin {
                    path: path.display().to_string(),
                    kind: "xll".into(),
                    functions,
                    notes: Vec::new(),
                })
        }));
        AddinList {
            native: cfg!(target_os = "linux"),
            loaded: loaded.collect(),
            ..Default::default()
        }
    }
}
