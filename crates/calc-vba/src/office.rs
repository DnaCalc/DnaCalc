//! The VBA project of an Office file, read from its `vbaProject.bin` part (theory 5a, dc-0f1k.4).
//!
//! The file belongs to calc-doc: the OPC package, the part, its relationship and content type, and
//! putting a changed part back on save. calc-doc hands over the part as an opaque blob. CalcVBA
//! (`calcvba-office`, built without its file and package handling) reads everything inside it: the
//! compound storage, MS-OVBA decompression, the `dir` stream with the modules, the code page and
//! the references. This module is the glue's view of that project; [`crate::events`] compiles it
//! and registers its public procedures as worksheet functions.
use calcvba_office as office;
use calcvba_symbol::manifest as sym;

/// What a module of the project is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OfficeModuleKind {
    Standard,
    Class,
    /// A document module: `ThisWorkbook` or a sheet's, bound to its document by code name.
    Document,
    /// A designer (UserForm): its code is not modelled.
    Designer,
}

/// One module: its name, its kind and its source as exported (with its `Attribute` lines).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OfficeModule {
    pub name: String,
    /// The module's stream in the project's `VBA` storage.
    pub stream_name: String,
    /// Byte offset of the compressed source in that stream (the compiled cache comes first).
    pub source_offset: usize,
    pub kind: OfficeModuleKind,
    /// Whether the directory marks the module private (`Option Private Module` aside).
    pub private: bool,
    pub source: String,
    /// For a document module, the host document type its `VB_Base` names
    /// (`Excel.Workbook`, `Excel.Worksheet`, `Excel.Chart`).
    pub document: Option<String>,
}

/// One reference of the project, in the project's order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OfficeReference {
    /// A registered type library: `libid` is the `*\G{guid}#major.minor#lcid#path#description`
    /// the VBE writes.
    TypeLibrary { name: String, libid: String },
    /// Another VBA project (a referenced .xlam or workbook).
    Project { name: String, path: String },
    /// An ActiveX control's type library.
    Control { name: String },
}

impl OfficeReference {
    /// The name VBA code qualifies the library's types with (`Scripting`, `stdole`).
    pub fn name(&self) -> &str {
        match self {
            Self::TypeLibrary { name, .. }
            | Self::Project { name, .. }
            | Self::Control { name } => name,
        }
    }
    /// Whether this is the MSForms library: the registered library by its GUID, or the control
    /// reference the form designer adds under that name.
    pub fn is_msforms(&self) -> bool {
        match self {
            Self::Control { name } => name.eq_ignore_ascii_case("MSForms"),
            _ => self.guid().as_deref() == Some(MSFORMS_LIBRARY),
        }
    }
    /// Whether this is another VBA project, such as the Solver add-in's.
    pub(crate) fn is_project(&self) -> bool {
        matches!(self, Self::Project { .. })
    }
    /// The library's GUID, upper case without braces, for a registered type library.
    pub fn guid(&self) -> Option<String> {
        let Self::TypeLibrary { libid, .. } = self else {
            return None;
        };
        let start = libid.find('{')? + 1;
        let end = start + libid[start..].find('}')?;
        Some(libid[start..end].to_ascii_uppercase())
    }
}

/// The VBA library itself (VBE7): built into CalcVBA's compiler.
pub(crate) const VBA_LIBRARY: &str = "000204EF-0000-0000-C000-000000000046";
/// The Excel object library: supplied from DNA Calc's committed object-model descriptor.
pub(crate) const EXCEL_LIBRARY: &str = "00020813-0000-0000-C000-000000000046";
/// The Office object library: supplied from DNA Calc's committed object-model descriptor.
pub(crate) const OFFICE_LIBRARY: &str = "2DF8D04C-5BFA-101B-BDE5-00AA0044DE52";
/// The Microsoft Forms 2.0 object library (FM20): supplied from DNA Calc's committed MSForms
/// descriptor on every platform (dc-1jia7).
pub(crate) const MSFORMS_LIBRARY: &str = "0D452EE1-E08F-101A-852E-02608C4D0BB4";
/// OLE Automation (stdole2.tlb): CalcVBA's catalogue knows it on every platform.
pub(crate) const STDOLE_LIBRARY: &str = "00020430-0000-0000-C000-000000000046";

/// A project as CalcVBA read it from the blob.
#[derive(Clone, Debug)]
pub struct OfficeProject {
    project: office::Project,
    modules: Vec<OfficeModule>,
    references: Vec<OfficeReference>,
    /// Whether the compound file read can be written back (see [`mini_chains`]).
    writable: Result<(), String>,
}

pub use crate::portability::ObjectModelNeed;
pub use calcvba_symbol::portability::{
    EntryStatus as PortabilityEntryStatus, Host as PortabilityHost, Report as PortabilityReport,
    Support as PortabilitySupport, TypeLibraryFinding as PortabilityReference, TypeLibraryState,
};

/// Joined CalcVBA static report and DnaCalc object-model descriptor needs for one host profile.
#[derive(Debug)]
pub struct PortabilityAnalysis {
    pub vba: PortabilityReport,
    pub object_model_needs: Vec<ObjectModelNeed>,
}

pub use calc_object_model::policy::HostKind as PortabilityHostKind;

impl PortabilityAnalysis {
    /// References the host cannot resolve, including libraries no procedure uses.
    pub fn dormant_references(&self) -> impl Iterator<Item = &PortabilityReference> {
        self.vba
            .references
            .iter()
            .filter(|reference| reference.state == TypeLibraryState::Unknown)
    }

    /// Procedure counts `(runs, may_stop, cannot_run)`.
    pub fn counts(&self) -> (usize, usize, usize) {
        let (mut runs, mut may_stop, mut cannot_run) = (0, 0, 0);
        for entry in &self.vba.procedures {
            match entry.status {
                PortabilityEntryStatus::Runs => runs += 1,
                PortabilityEntryStatus::MayStop => may_stop += 1,
                PortabilityEntryStatus::CannotRun => cannot_run += 1,
            }
        }
        (runs, may_stop, cannot_run)
    }

    /// The review a portability badge shows (`dnacalc portability`, DNA Calc's workbook and the
    /// Formula Explorer's VBA panel): `unknown_references`, `partial_report`, `cannot_run`,
    /// `some_cannot_run`, `may_stop`, `runs_with_emulation` or `runs`.
    pub fn review(&self) -> &'static str {
        if self.dormant_references().next().is_some() {
            return "unknown_references";
        }
        if !self.vba.analysis_complete || !self.vba.effects_complete {
            return "partial_report";
        }
        let (runs, may_stop, cannot_run) = self.counts();
        let total = runs + may_stop + cannot_run;
        let emulated = |support: PortabilitySupport| {
            matches!(
                support,
                PortabilitySupport::Shim
                    | PortabilitySupport::Replace
                    | PortabilitySupport::Mediated
            )
        };
        if total > 0 && cannot_run == total {
            "cannot_run"
        } else if cannot_run > 0 {
            "some_cannot_run"
        } else if may_stop > 0 {
            "may_stop"
        } else if self
            .object_model_needs
            .iter()
            .any(|need| emulated(need.verdict))
            || self
                .vba
                .procedures
                .iter()
                .any(|proc| proc.may.iter().any(|effect| emulated(effect.verdict)))
        {
            "runs_with_emulation"
        } else {
            "runs"
        }
    }
}

/// The size limits CalcVBA reads a project blob under (the whole blob, the `dir` stream, the
/// module count, each module's and all modules' source).
pub use office::ReadLimits as OfficeReadLimits;

/// Reads a `vbaProject.bin` blob under CalcVBA's default limits. Nothing is compiled or run.
pub fn read_office_project(blob: &[u8]) -> Result<OfficeProject, String> {
    read_office_project_with(blob, &OfficeReadLimits::default())
}

/// [`read_office_project`] under `limits`.
pub fn read_office_project_with(
    blob: &[u8],
    limits: &OfficeReadLimits,
) -> Result<OfficeProject, String> {
    finish_office_project_read(blob, office::Project::read_bin_with_limits(blob, limits))
}

/// Reads a saved project for macro preparation, including projects locked for viewing.
pub fn read_office_project_for_execution(blob: &[u8]) -> Result<OfficeProject, String> {
    finish_office_project_read(
        blob,
        office::Project::read_bin_for_execution(blob, &OfficeReadLimits::default()),
    )
}

fn finish_office_project_read(
    blob: &[u8],
    project: office::Result<office::Project>,
) -> Result<OfficeProject, String> {
    let project = project.map_err(|error| error.to_string())?;
    let mut read = OfficeProject::of(project)?;
    read.writable = mini_chains(blob);
    Ok(read)
}

/// Whether every stream's chain of mini sectors in the compound file `blob` ends inside the mini
/// FAT: writing a project back opens the file it was read from and frees the chains of the streams
/// it removes or replaces, and the `cfb` crate follows a mini chain with no bounds check (dc-pun36:
/// a `__SRP_0` stream starting at mini sector 1078 of 173 panicked). The mini FAT is the one `cfb`
/// keeps, its trailing free entries dropped; a read the reader did not need never touches the
/// chains, so only the write is refused.
fn mini_chains(blob: &[u8]) -> Result<(), String> {
    const END_OF_CHAIN: u32 = 0xFFFF_FFFE;
    const FREE: u32 = 0xFFFF_FFFF;
    const MAX_REGULAR: u32 = 0xFFFF_FFFA;
    let refuse = |what: &str| Err(format!("the VBA project's compound file {what}, so it is not written back"));
    let u32_at = |at: usize| blob.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    let (Some(shift), Some(cutoff), Some(first_minifat), Some(first_directory)) =
        (blob.get(30..32), u32_at(56), u32_at(60), u32_at(48))
    else {
        return refuse("has no header");
    };
    let shift = u16::from_le_bytes([shift[0], shift[1]]);
    let version = blob.get(26).copied().unwrap_or(3);
    if !(9..=12).contains(&shift) {
        return refuse("has an unreadable sector size");
    }
    let sector_len = 1usize << shift;
    let sector = |index: u32| -> Option<&[u8]> {
        let start = (index as usize).checked_add(1)?.checked_mul(sector_len)?;
        blob.get(start..start.checked_add(sector_len)?)
    };
    let words = |bytes: &[u8]| -> Vec<u32> {
        bytes.chunks_exact(4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect()
    };
    // The FAT: the header's 109 DIFAT entries, then the DIFAT sectors' (each ends with the next).
    let num_fat = u32_at(44).unwrap_or(0) as usize;
    let mut fat_sectors: Vec<u32> = (0..109).filter_map(|i| u32_at(76 + 4 * i)).filter(|&s| s < MAX_REGULAR).collect();
    let (mut difat, mut difat_read) = (u32_at(68).unwrap_or(END_OF_CHAIN), 0usize);
    while difat < MAX_REGULAR && fat_sectors.len() < num_fat {
        let Some(bytes) = sector(difat) else { return refuse("has a DIFAT sector past its end") };
        let entries = words(bytes);
        let (next, held) = entries.split_last().expect("a sector holds words");
        fat_sectors.extend(held.iter().copied().filter(|&s| s < MAX_REGULAR));
        difat = *next;
        difat_read += 1;
        if difat_read > blob.len() / sector_len {
            return refuse("has a DIFAT chain that does not end");
        }
    }
    fat_sectors.truncate(num_fat);
    let mut fat = Vec::new();
    for &index in &fat_sectors {
        let Some(bytes) = sector(index) else { return refuse("has a FAT sector past its end") };
        fat.extend(words(bytes));
    }
    // A chain's entries, each inside `table`, each once, to its end.
    let chain = |start: u32, table: &[u32]| -> Option<Vec<u32>> {
        let mut out = Vec::new();
        let mut at = start;
        while at != END_OF_CHAIN {
            if at as usize >= table.len() || out.len() >= table.len() {
                return None;
            }
            out.push(at);
            at = table[at as usize];
        }
        let mut seen = out.clone();
        seen.sort_unstable();
        seen.dedup();
        (seen.len() == out.len()).then_some(out)
    };
    let Some(minifat_sectors) = chain(first_minifat, &fat) else { return refuse("has a broken mini FAT chain") };
    let mut minifat = Vec::new();
    for index in minifat_sectors {
        let Some(bytes) = sector(index) else { return refuse("has a mini FAT sector past its end") };
        minifat.extend(words(bytes));
    }
    while minifat.last() == Some(&FREE) {
        minifat.pop();
    }
    let Some(directory) = chain(first_directory, &fat) else { return refuse("has a broken directory chain") };
    for index in directory {
        let Some(bytes) = sector(index) else { return refuse("has a directory sector past its end") };
        for entry in bytes.chunks_exact(128) {
            // A stream (type 2) under the cutoff lives in the mini stream; a version 3 file's
            // size is its low 32 bits.
            let mut size = u64::from_le_bytes(entry[120..128].try_into().expect("8 bytes"));
            if version == 3 {
                size &= 0xFFFF_FFFF;
            }
            let start = u32::from_le_bytes([entry[116], entry[117], entry[118], entry[119]]);
            if entry[66] == 2 && size < u64::from(cutoff) && chain(start, &minifat).is_none() {
                return refuse("has a stream whose mini sector chain leaves the mini FAT");
            }
        }
    }
    Ok(())
}

impl OfficeProject {
    fn of(project: office::Project) -> Result<Self, String> {
        let modules = project
            .modules
            .iter()
            .map(|module| {
                Ok(OfficeModule {
                    name: module.name.clone(),
                    stream_name: module.stream_name.clone(),
                    source_offset: module.text_offset() as usize,
                    private: module.private,
                    kind: match module.kind {
                        office::ModuleKind::Standard => OfficeModuleKind::Standard,
                        office::ModuleKind::Class => OfficeModuleKind::Class,
                        office::ModuleKind::Document => OfficeModuleKind::Document,
                        office::ModuleKind::Form => OfficeModuleKind::Designer,
                    },
                    source: module.source.clone(),
                    document: module.host_document_type().map_err(|e| e.to_string())?,
                })
            })
            .collect::<Result<Vec<_>, String>>()?;
        let references = project
            .references
            .iter()
            .map(|reference| match &reference.kind {
                office::ReferenceKind::Registered { libid } => OfficeReference::TypeLibrary {
                    name: reference.name.clone(),
                    libid: libid.clone(),
                },
                office::ReferenceKind::Project { absolute, .. } => OfficeReference::Project {
                    name: reference.name.clone(),
                    path: absolute.clone(),
                },
                office::ReferenceKind::Control { .. } => OfficeReference::Control {
                    name: reference.name.clone(),
                },
            })
            .collect();
        Ok(Self {
            project,
            modules,
            references,
            writable: Ok(()),
        })
    }

    /// The project's name (`VBAProject` unless renamed).
    pub fn name(&self) -> &str {
        &self.project.properties.name
    }
    /// The code page the project's text is stored in.
    pub fn code_page(&self) -> u16 {
        self.project.properties.codepage
    }
    /// The modules, in the project's order.
    pub fn modules(&self) -> &[OfficeModule] {
        &self.modules
    }
    /// The references, in the project's order.
    pub fn references(&self) -> &[OfficeReference] {
        &self.references
    }

    /// [`OfficeProject::portability_analysis`] on a host of `kind`: the dialect host it reads as,
    /// under that host's profile of facility provisions. Nothing is resolved or run.
    pub fn portability_on(&self, kind: PortabilityHostKind) -> Result<PortabilityAnalysis, String> {
        self.portability_with(kind, None)
    }

    /// [`Self::portability_on`] for the project of an open workbook, whose forms and sheets give
    /// its modules the controls in `members`.
    pub fn portability_in_workbook(
        &self,
        kind: PortabilityHostKind,
        members: &WorkbookMembers,
    ) -> Result<PortabilityAnalysis, String> {
        self.portability_with(kind, Some(members))
    }

    fn portability_with(
        &self,
        kind: PortabilityHostKind,
        members: Option<&WorkbookMembers>,
    ) -> Result<PortabilityAnalysis, String> {
        let host = match kind {
            PortabilityHostKind::Windows => PortabilityHost::Windows,
            PortabilityHostKind::Macos => PortabilityHost::MacOs,
            PortabilityHostKind::Linux
            | PortabilityHostKind::Server
            | PortabilityHostKind::WebHosted => PortabilityHost::Linux,
            PortabilityHostKind::WebWasm => PortabilityHost::Browser,
            PortabilityHostKind::Wasi => PortabilityHost::Wasi,
        };
        let profile = calc_object_model::policy::HostProfile::new(kind);
        self.analyse(host, &|need| profile.provision(need), members)
    }

    /// Analyse this workbook's source and references without running VBA.
    pub fn portability_report(&self, host: PortabilityHost) -> Result<PortabilityReport, String> {
        Ok(self
            .portability_analysis(host, &|_| calc_object_model::policy::Provision::Native)?
            .vba)
    }

    /// Analyse this workbook's source, references, and object-model descriptor needs against a
    /// target host's facility provisions without running VBA. On Windows, a report for Windows
    /// reads the registered type libraries the project refers to, as compiling it does.
    pub fn portability_analysis(
        &self,
        host: PortabilityHost,
        provision: &dyn Fn(calc_object_model::descriptor::Need) -> calc_object_model::policy::Provision,
    ) -> Result<PortabilityAnalysis, String> {
        self.analyse(host, provision, None)
    }

    fn analyse(
        &self,
        host: PortabilityHost,
        provision: &dyn Fn(calc_object_model::descriptor::Need) -> calc_object_model::policy::Provision,
        members: Option<&WorkbookMembers>,
    ) -> Result<PortabilityAnalysis, String> {
        use calcvba_symbol::portability::{ParseIssue, check_project};

        let mut source = self.project.clone();
        let mut unknown = Vec::new();
        source.references = std::mem::take(&mut source.references)
            .into_iter()
            .zip(&self.references)
            .filter_map(|(reference, original)| {
                // Analyse only the workbook. Sibling projects and invalid library references
                // surface as unknown without removing the workbook's other source from the report.
                if matches!(original, OfficeReference::Project { .. })
                    || reference.compiler_reference().is_err()
                {
                    unknown.push(PortabilityReference {
                        project: self.name().to_owned(),
                        name: original.name().to_owned(),
                        guid: original.guid(),
                        state: TypeLibraryState::Unknown,
                    });
                    None
                } else {
                    Some(reference)
                }
            })
            .collect();
        #[cfg(not(target_arch = "wasm32"))]
        let mut object_model_needs = Vec::new();
        #[cfg(target_arch = "wasm32")]
        let object_model_needs = Vec::new();
        let table = crate::typelib_table::TypeLibraryTable::new();
        let analysis = source
            .to_manifest()
            .map_err(|error| error.to_string())
            .and_then(|manifest| {
                let mut report = check_project(std::slice::from_ref(&manifest), host)?;
                apply_typelib_table(&mut report, &table, host);
                mark_registered_references(&mut report, &manifest);
                crate::portability::remap_report_findings(&mut report, provision);
                #[cfg(not(target_arch = "wasm32"))]
                {
                    object_model_needs =
                        bind_portability_effects(&manifest, &mut report, provision, members);
                }
                Ok(report)
            });
        let mut report = match analysis {
            Ok(report) => report,
            Err(error) => {
                // Source analysis can fail after the reference table has been decoded.
                source.modules.clear();
                source.properties.constants.clear();
                let manifest = source.to_manifest().map_err(|error| error.to_string())?;
                let mut report = check_project(std::slice::from_ref(&manifest), host)?;
                apply_typelib_table(&mut report, &table, host);
                mark_registered_references(&mut report, &manifest);
                crate::portability::remap_report_findings(&mut report, provision);
                report.analysis_complete = false;
                report.parse_errors.push(ParseIssue {
                    project: manifest.project_name.clone(),
                    module: String::new(),
                    line: 0,
                    message: error,
                });
                report
            }
        };
        report.references.extend(unknown);
        Ok(PortabilityAnalysis {
            vba: report,
            object_model_needs,
        })
    }

    /// The same project with the code of `name` replaced (or a standard or class module of that
    /// name added). `code` is the body as the VBE shows it, without `Attribute` lines.
    pub fn with_module(
        &self,
        name: &str,
        kind: OfficeModuleKind,
        code: &str,
    ) -> Result<OfficeProject, String> {
        let kind = match kind {
            OfficeModuleKind::Standard => office::ModuleKind::Standard,
            OfficeModuleKind::Class => office::ModuleKind::Class,
            OfficeModuleKind::Document => office::ModuleKind::Document,
            OfficeModuleKind::Designer => office::ModuleKind::Form,
        };
        let mut project = self.project.clone();
        project
            .put_module(name, kind, code)
            .map_err(|e| e.to_string())?;
        let mut changed = Self::of(project)?;
        changed.writable = self.writable.clone();
        // `to_blob` writes every module's source from offset 0 (the compiled cache is dropped), so
        // the offsets this project reports are the written blob's, not the blob it was read from.
        for module in &mut changed.modules {
            module.source_offset = 0;
        }
        Ok(changed)
    }

    /// Writes the project as a folder that editors and CalcVBA's tools open: a `.basproj` file and a
    /// source file for each module. `folder` must not exist yet. Gives the `.basproj` file. A
    /// project locked for viewing is refused.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn export_folder(&self, folder: &std::path::Path) -> Result<std::path::PathBuf, String> {
        self.project.export_folder(folder).map_err(|e| e.to_string())
    }

    /// The project in a folder that [`Self::export_folder`] wrote, as the files now are. What
    /// writing `self` back needs still holds for it.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn read_folder(&self, basproj: &std::path::Path) -> Result<OfficeProject, String> {
        let mut read = Self::of(office::Project::from_folder(basproj).map_err(|e| e.to_string())?)?;
        read.writable = self.writable.clone();
        Ok(read)
    }

    /// The blob of this project, as calc-doc puts it back into the file. A project read and not
    /// changed is written by its owner as the bytes it was read from, never through here.
    pub fn to_blob(&self) -> Result<Vec<u8>, String> {
        self.writable.clone()?;
        self.project.to_bin().map_err(|e| e.to_string())
    }

    /// The type-library references the compiler resolves itself: every reference but VBA's own
    /// library and Excel's (which the glue binds to DNA's objects). Another VBA project, such as
    /// the Solver add-in's, is left out: one project is compiled at a time (dc-0f1k.4), so a
    /// procedure that uses its names fails when it is called and the others run.
    pub(crate) fn compiler_references(&self) -> Result<Vec<sym::ProjectReference>, String> {
        let mut references = Vec::new();
        for (reference, held) in self.references.iter().zip(&self.project.references) {
            match reference {
                OfficeReference::Project { .. } => {}
                _ if reference.is_msforms() => {}
                OfficeReference::TypeLibrary { .. }
                    if matches!(
                        reference.guid().as_deref(),
                        Some(VBA_LIBRARY | EXCEL_LIBRARY | OFFICE_LIBRARY | MSFORMS_LIBRARY)
                    ) => {}
                _ => references.push(held.type_library().map_err(|e| e.to_string())?),
            }
        }
        Ok(references)
    }

    /// Whether the project lists the MSForms library (by its GUID).
    pub fn lists_msforms(&self) -> bool {
        self.references.iter().any(OfficeReference::is_msforms)
    }

    /// The references that need the platform's registered type libraries (all but VBA, Excel,
    /// Office and OLE Automation), by the name code uses.
    pub fn com_references(&self) -> Vec<&OfficeReference> {
        self.references
            .iter()
            .filter(|reference| {
                !reference.is_msforms()
                    && !matches!(
                        reference.guid().as_deref(),
                        Some(VBA_LIBRARY | EXCEL_LIBRARY | OFFICE_LIBRARY | STDOLE_LIBRARY)
                    )
            })
            .collect()
    }
}

/// The members an open workbook gives its project's modules, which the project's own source does
/// not hold and a run declares before it compiles.
#[derive(Clone, Debug, Default)]
pub struct WorkbookMembers {
    /// Each form's source with its controls declared, by module name.
    pub forms: std::collections::BTreeMap<String, String>,
    /// Carries the worksheets' controls
    /// ([`crate::events::ProjectReferences::add_worksheet_controls`]).
    pub references: crate::events::ProjectReferences,
}

#[cfg(not(target_arch = "wasm32"))]
impl WorkbookMembers {
    /// `manifest` as a run compiles it.
    fn add_to(&self, manifest: &sym::SymbolProjectManifest) -> sym::SymbolProjectManifest {
        let mut manifest = manifest.clone();
        let mut msforms = self.references.msforms;
        for module in &mut manifest.modules {
            if module.module_kind == sym::ModuleKind::Form {
                if let Some(source) = self.forms.get(&module.module_name) {
                    module.source.clone_from(source);
                }
                module.module_kind = sym::ModuleKind::Document;
                module.attributes.host_document_type = Some("MSForms.UserForm".into());
                module.attributes.vb_predeclared_id = true;
                msforms = true;
            }
            self.references.append_worksheet_controls(module);
        }
        // A run always supplies the first two, in this order before the project's own references.
        let supplied = [
            ("Excel", EXCEL_LIBRARY, true),
            ("Office", OFFICE_LIBRARY, true),
            ("MSForms", MSFORMS_LIBRARY, msforms),
        ];
        let mut at = 0;
        for (name, guid, needed) in supplied {
            let listed = manifest.references.iter().position(|reference| {
                matches!(reference, sym::ProjectReference::TypeLibrary { name: known, .. } if known.eq_ignore_ascii_case(name))
            });
            let reference = match listed {
                Some(index) => manifest.references.remove(index),
                None if needed => sym::ProjectReference::TypeLibrary {
                    name: name.into(),
                    guid: Some(format!("{{{guid}}}")),
                    version_major: None,
                    version_minor: None,
                    lcid: None,
                    import_lib: None,
                },
                None => continue,
            };
            manifest.references.insert(at, reference);
            at += 1;
        }
        manifest
    }
}

fn apply_typelib_table(
    report: &mut PortabilityReport,
    table: &crate::typelib_table::TypeLibraryTable,
    host: PortabilityHost,
) {
    for reference in &mut report.references {
        if reference.state == TypeLibraryState::Implemented {
            continue;
        }
        // Keep CalcVBA's dictionary-only refinement for Scripting so FileSystemObject off
        // Windows stays flagged until replaced.
        let is_scripting = reference
            .guid
            .as_deref()
            .is_some_and(|g| {
                crate::typelib_table::normalize_guid(g)
                    == crate::typelib_table::SCRIPTING_LIBRARY
            })
            || reference.name.eq_ignore_ascii_case("Scripting");
        if is_scripting {
            continue;
        }
        let state = table.classify(reference.guid.as_deref(), Some(reference.name.as_str()));
        if state != reference.state {
            reference.state = state;
            for finding in &mut report.findings {
                if finding.feature == "Early-bound reference"
                    && finding
                        .detail
                        .as_deref()
                        .is_some_and(|d| d.starts_with(&reference.name))
                {
                    finding.verdict = match state {
                        TypeLibraryState::Implemented => {
                            if host == PortabilityHost::Windows {
                                PortabilitySupport::Native
                            } else {
                                PortabilitySupport::Replace
                            }
                        }
                        TypeLibraryState::TypesOnly => {
                            if host == PortabilityHost::Windows {
                                PortabilitySupport::Native
                            } else {
                                PortabilitySupport::Reject
                            }
                        }
                        TypeLibraryState::Unknown => PortabilitySupport::Reject,
                    };
                }
            }
        }
    }
}

/// Whether a report for `host` can ask this machine's registered type libraries.
fn reads_registered_libraries(host: PortabilityHost) -> bool {
    cfg!(windows) && host == PortabilityHost::Windows
}

fn mark_registered_references(
    report: &mut PortabilityReport,
    manifest: &sym::SymbolProjectManifest,
) {
    if reads_registered_libraries(report.host) {
        mark_references_resolved_by(report, manifest, &calcvba_symbol::CatalogTypeLibResolver);
    }
}

/// A reference no table knows is a working one when `resolver`, which compiles the project,
/// finds its library.
fn mark_references_resolved_by(
    report: &mut PortabilityReport,
    manifest: &sym::SymbolProjectManifest,
    resolver: &dyn calcvba_symbol::TypeLibResolver,
) {
    for reference in &manifest.references {
        let sym::ProjectReference::TypeLibrary {
            name,
            guid,
            version_major,
            version_minor,
            lcid,
            import_lib,
        } = reference
        else {
            continue;
        };
        let Some(entry) = report.references.iter_mut().find(|entry| {
            entry.state == TypeLibraryState::Unknown && entry.name == *name && entry.guid == *guid
        }) else {
            continue;
        };
        let request = calcvba_com::TypeLibResolveRequest {
            reference_name: name.clone(),
            requested_coclass: None,
            importlib_hint: import_lib.clone(),
            libid_hint: guid.clone(),
            major_version_hint: *version_major,
            minor_version_hint: *version_minor,
            lcid_hint: *lcid,
        };
        if resolver.resolve(&request).is_none() {
            continue;
        }
        entry.state = TypeLibraryState::Implemented;
        let detail = guid.as_ref().map_or_else(|| name.clone(), |guid| format!("{name} ({guid})"));
        for finding in &mut report.findings {
            if finding.feature == "Early-bound reference"
                && finding.detail.as_deref() == Some(detail.as_str())
            {
                finding.verdict = PortabilitySupport::Native;
            }
        }
    }
}

/// Whether DNA Calc itself serves what `found` asks: its object model's interfaces and events,
/// and the application object of an unqualified member such as `ActiveSheet`. The report states
/// those in `object_model_needs`.
#[cfg(not(target_arch = "wasm32"))]
fn is_own_object(found: &calcvba_symbol::portability::OutsideUse) -> bool {
    use calc_object_model::descriptor::{Descriptor, Guid};
    use calcvba_symbol::portability::OutsideRequest;
    let described = |guid: &str| {
        Guid::parse(guid)
            .is_some_and(|guid| Descriptor::get().by_guid(&guid).is_some())
    };
    match (&found.iid, &found.class) {
        (Some(iid), _) => described(iid),
        (None, Some(class)) if found.request == OutsideRequest::ApplicationObject => {
            described(class)
                || class.eq_ignore_ascii_case(crate::descriptor::GLOBAL_GUID_TEXT)
                || class
                .split_once('.')
                .is_some_and(|(library, name)| Descriptor::get().id_in(library, name).is_some())
        }
        _ => false,
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn bind_portability_effects(
    manifest: &sym::SymbolProjectManifest,
    report: &mut PortabilityReport,
    provision: &dyn Fn(calc_object_model::descriptor::Need) -> calc_object_model::policy::Provision,
    members: Option<&WorkbookMembers>,
) -> Vec<ObjectModelNeed> {
    let compiled = members.map(|members| members.add_to(manifest));
    let manifest = compiled.as_ref().unwrap_or(manifest);
    let own = crate::descriptor::DescriptorTypeLibResolver {
        has_workbook: true,
        events: crate::events::DocumentEvents::All,
    };
    let table = crate::typelib_table::TypeLibraryTable::new();
    let mut libraries = vec![
        "stdole".to_owned(),
        "Scripting".to_owned(),
        "VBScript_RegExp_55".to_owned(),
        "VBIDE".to_owned(),
    ];
    if reads_registered_libraries(report.host) {
        libraries.extend(manifest.references.iter().filter_map(|reference| match reference {
            sym::ProjectReference::TypeLibrary { name, .. } => Some(name.clone()),
            _ => None,
        }));
    }
    let resolver = crate::descriptor::WithReferences {
        own: &own,
        types_only: &table,
        libraries: &libraries,
        guarded: false,
    };
    let Ok(units) = calcvba_bind::bind_projects_with_source_procedures(
        std::slice::from_ref(manifest),
        &resolver,
    ) else {
        return Vec::new();
    };
    if members.is_none() && units.iter().any(|unit| !unit.refused.is_empty()) {
        // A procedure may be refused only because it names a control of a form or a sheet.
        return Vec::new();
    }
    let Ok(programs) = units
        .iter()
        .map(|unit| calcvba_oxir::elaborate::elaborate(&unit.core))
        .collect::<Result<Vec<_>, _>>()
    else {
        return Vec::new();
    };
    let program_refs: Vec<_> = programs.iter().collect();
    let mut effects = calcvba_bind::portability::check_bound_projects(
        &units,
        &program_refs,
        report.host,
        Default::default(),
    );
    let object_model_needs =
        crate::portability::join_descriptor_effects(&program_refs, report, &mut effects, provision);
    let mut originals = std::collections::BTreeMap::new();
    let mut offset = 0;
    for (unit, program) in units.iter().zip(&programs) {
        originals.extend(
            unit.procedures
                .iter()
                .map(|entry| (offset + entry.index, entry)),
        );
        offset += program.funcs.len();
    }
    report.procedures = effects
        .procedures
        .into_iter()
        .enumerate()
        .filter_map(|(index, mut entry)| {
            let source = originals.get(&index)?;
            entry.module.clone_from(&source.module);
            entry.procedure.clone_from(&source.name);
            Some(entry)
        })
        .collect();
    report.effects_complete = effects.effects_complete;
    report.outside = effects.outside;
    report.outside.retain(|found| !is_own_object(found));
    let hidden = crate::events::hidden_lines(
        manifest.modules.iter().map(|module| (module.module_name.as_str(), module.source.as_str())),
    );
    for site in report.outside.iter_mut().flat_map(|found| &mut found.sites) {
        if let Some(line) = &mut site.line {
            *line = crate::events::editor_line(&hidden, &site.module, *line);
        }
    }
    object_model_needs
}

#[cfg(test)]
mod tests {
    use super::*;

    // The form designer adds MSForms as a control reference, not a registered library: both
    // spellings are the MSForms library that DNA Calc supplies (dc-1jia7).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn msforms_is_recognised_as_a_control_reference_and_as_the_registered_library() {
        assert!(OfficeReference::Control { name: "MSForms".into() }.is_msforms());
        assert!(
            OfficeReference::TypeLibrary {
                name: "MSForms".into(),
                libid: r"*\G{0D452EE1-E08F-101A-852E-02608C4D0BB4}#2.0#0#C:\Windows\System32\FM20.DLL#Microsoft Forms 2.0 Object Library".into(),
            }
            .is_msforms()
        );
        assert!(!OfficeReference::Control { name: "RefEdit".into() }.is_msforms());
        assert!(!OfficeReference::Project { name: "MSForms".into(), path: "x.xlam".into() }.is_msforms());
    }

    /// Many workbooks refer to the Solver add-in's project. The rest of their macros run without it.
    #[test]
    fn a_reference_to_another_vba_project_does_not_stop_the_project() {
        let blob = include_bytes!("../tests/fixtures/local-vbaProject.bin");
        let mut project = office::Project::read_bin(blob).unwrap();
        project.references.push(office::Reference {
            name: "Solver".into(),
            kind: office::ReferenceKind::Project {
                absolute: r"*\CC:\Office\Library\SOLVER\SOLVER.XLAM".into(),
                relative: "SOLVER.XLAM".into(),
                major: 1,
                minor: 0,
            },
        });
        let project = OfficeProject::of(project).unwrap();
        assert!(project.references().iter().any(OfficeReference::is_project));
        assert!(!format!("{:?}", project.compiler_references().unwrap()).contains("Solver"));
    }

    /// A project that refers to one library and to one nobody has.
    fn two_references(known: (&str, &str)) -> sym::SymbolProjectManifest {
        let library = |name: &str, guid: &str| sym::ProjectReference::TypeLibrary {
            name: name.into(),
            guid: Some(guid.into()),
            version_major: Some(1),
            version_minor: Some(0),
            lcid: Some(0),
            import_lib: None,
        };
        let mut manifest =
            calcvba_symbol::portability::source_manifest("M", "Sub Go()\nEnd Sub\n");
        manifest.references = vec![
            library(known.0, known.1),
            library("Nobody", "{11111111-2222-3333-4444-555555555555}"),
        ];
        manifest
    }

    fn report_with(
        manifest: &sym::SymbolProjectManifest,
        resolver: &dyn calcvba_symbol::TypeLibResolver,
    ) -> Vec<(String, TypeLibraryState, PortabilitySupport)> {
        let mut report = calcvba_symbol::portability::check_project(
            std::slice::from_ref(manifest),
            PortabilityHost::Windows,
        )
        .unwrap();
        mark_references_resolved_by(&mut report, manifest, resolver);
        let verdicts = report.findings.iter().filter(|f| f.feature == "Early-bound reference");
        report
            .references
            .iter()
            .zip(verdicts)
            .map(|(reference, finding)| (reference.name.clone(), reference.state, finding.verdict))
            .collect()
    }

    /// The report of the Windows host says of a reference what compiling the project finds
    /// (dc-z07hc).
    #[test]
    fn a_reference_the_compiler_resolves_is_not_dormant() {
        struct OneLibrary;
        impl calcvba_symbol::TypeLibResolver for OneLibrary {
            fn resolve(
                &self,
                request: &calcvba_com::TypeLibResolveRequest,
            ) -> Option<calcvba_com::TypeLibMetadataBlob> {
                (request.reference_name == "Known").then(|| {
                    let mut catalog = request.clone();
                    catalog.reference_name = "stdole".into();
                    catalog.libid_hint = None;
                    calcvba_symbol::CatalogTypeLibResolver.resolve(&catalog).unwrap()
                })
            }
        }
        let manifest = two_references(("Known", "{AAAAAAAA-2222-3333-4444-555555555555}"));
        assert_eq!(
            report_with(&manifest, &OneLibrary),
            [
                ("Known".into(), TypeLibraryState::Implemented, PortabilitySupport::Native),
                ("Nobody".into(), TypeLibraryState::Unknown, PortabilitySupport::Reject),
            ]
        );
    }

    /// The Task Scheduler library, which every Windows registers and no table lists.
    #[cfg(windows)]
    #[test]
    fn a_registered_library_is_not_dormant() {
        let manifest =
            two_references(("TaskScheduler", "{E34CB9F1-C7F7-424C-BE29-027DCC09363A}"));
        assert_eq!(
            report_with(&manifest, &calcvba_symbol::CatalogTypeLibResolver),
            [
                ("TaskScheduler".into(), TypeLibraryState::Implemented, PortabilitySupport::Native),
                ("Nobody".into(), TypeLibraryState::Unknown, PortabilitySupport::Reject),
            ]
        );
    }
}
