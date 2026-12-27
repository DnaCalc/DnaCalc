//! `Workbook.VBProject` and `Application.VBE` (dc-oxh8w.41): macros and add-ins that read and write macro code, by the library
//! VBIDE. The project is CalcVBA's reading of the workbook's `vbaProject.bin`; every change is written back into the
//! workbook at once and saved with it, and Undo does not take it back. A workbook without a project shows the modules
//! that Excel gives it, those of the workbook and its sheets, and has a project from the first change on.
//!
//! As in Excel a person must first allow it ([`crate::HostRuntime::set_macro_code_access`]); it is off by default. A Guarded
//! macro never gets it. The answers are those of Excel 16.0.20729 (26 Dec 2026, VbideQuestions.bas); text put into a module gets
//! the spaces and keywords of the editor ([`super::module_text::tidy`]), not the spelling of the other names.
use super::module_text::{self, Procedure, Sought};
use super::*;
use calc_doc_model::SheetKind;
use calc_object_model::descriptor::Member;
use calc_object_model::{BookPart, CodePlace, Handler};
use calcvba_office::{Module, ModuleKind, Project, Reference, ReferenceKind};
use calcforms_formfile::FormFile;
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::sync::Arc;

pub(super) const CODE: &str = "dc-oxh8w.41";

/// What a `VBComponent.Properties` of the workbook lists.
const BOOK_PROPERTIES: &str = "\
    Application Creator Parent AcceptLabelsInFormulas ActiveChart ActiveSheet Author AutoUpdateFrequency \
    AutoUpdateSaveChanges ChangeHistoryDuration BuiltinDocumentProperties Charts CodeName _CodeName Colors CommandBars \
    Comments ConflictResolution Container CreateBackup CustomDocumentProperties Date1904 DialogSheets \
    DisplayDrawingObjects FileFormat FullName HasMailer HasPassword HasRoutingSlip IsAddin Keywords Mailer Modules \
    MultiUserEditing Name Names OnSave OnSheetActivate OnSheetDeactivate Path PersonalViewListSettings \
    PersonalViewPrintSettings PrecisionAsDisplayed ProtectStructure ProtectWindows ReadOnly _ReadOnlyRecommended \
    RevisionNumber Routed RoutingSlip Saved SaveLinkValues Sheets ShowConflictHistory Styles Subject Title \
    UpdateRemoteReferences UserControl UserStatus CustomViews Windows Worksheets WriteReserved WriteReservedBy \
    Excel4IntlMacroSheets Excel4MacroSheets TemplateRemoveExtData HighlightChangesOnScreen KeepChangeHistory \
    ListChangesOnNewSheet VBProject IsInplace PublishObjects WebOptions HTMLProject EnvelopeVisible CalculationVersion \
    VBASigned ShowPivotTableFieldList UpdateLinks EnableAutoRecover RemovePersonalInformation FullNameURLEncoded Password \
    WritePassword PasswordEncryptionProvider PasswordEncryptionAlgorithm PasswordEncryptionKeyLength \
    PasswordEncryptionFileProperties ReadOnlyRecommended SmartTagOptions Permission SharedWorkspace Sync XmlNamespaces \
    XmlMaps SmartDocument DocumentLibraryVersions InactiveListBorderVisible DisplayInkComments ContentTypeProperties \
    Connections Signatures ServerPolicy DocumentInspectors ServerViewableItems TableStyles DefaultTableStyle \
    DefaultPivotTableStyle CheckCompatibility HasVBProject CustomXMLParts Final Research Theme Excel8CompatibilityMode \
    ConnectionsDisabled ShowPivotChartActiveFields IconSets EncryptionProvider DoNotPromptForConvert ForceFullCalculation \
    SlicerCaches ActiveSlicer DefaultSlicerStyle AccuracyVersion CaseSensitive UseWholeCellCriteria UseWildcards \
    PivotTables Model ChartDataPointTrack DefaultTimelineStyle Queries WorkIdentity AutoSaveOn SensitivityLabel \
    ExternalCodeServiceTimeout CompatibilityVersion PythonRuntime";

/// And that of a worksheet.
const SHEET_PROPERTIES: &str = "\
    Application Creator Parent CodeName _CodeName Index Name Next OnDoubleClick OnSheetActivate OnSheetDeactivate \
    PageSetup Previous ProtectContents ProtectDrawingObjects ProtectionMode ProtectScenarios Visible Shapes \
    TransitionExpEval AutoFilterMode EnableCalculation Cells CircularReference Columns ConsolidationFunction \
    ConsolidationOptions ConsolidationSources DisplayAutomaticPageBreaks EnableAutoFilter EnableSelection EnableOutlining \
    EnablePivotTable FilterMode Names OnCalculate OnData OnEntry Outline Range Rows ScrollArea StandardHeight \
    StandardWidth TransitionFormEntry Type UsedRange HPageBreaks VPageBreaks QueryTables DisplayPageBreaks Comments \
    Hyperlinks _DisplayRightToLeft _AutoFilter DisplayRightToLeft Scripts Tab MailEnvelope CustomProperties SmartTags \
    Protection ListObjects EnableFormatConditionsCalculation _Sort PrintedCommentPages CommentsThreaded AutoFilter Sort \
    NamedSheetViews";

/// Libraries that macros add by their number: name, GUID, major, minor, file, description.
const LIBRARIES: [(&str, &str, u32, u32, &str, &str); 12] = [
    ("Scripting", "{420B2830-E718-11CF-893D-00A0C9054228}", 1, 0, "C:\\Windows\\System32\\scrrun.dll", "Microsoft Scripting Runtime"),
    ("VBScript_RegExp_55", "{3F4DACA7-160D-11D2-A8E9-00104B365C9F}", 5, 5, "C:\\Windows\\System32\\vbscript.dll\\3", "Microsoft VBScript Regular Expressions 5.5"),
    ("VBIDE", "{0002E157-0000-0000-C000-000000000046}", 5, 3, "C:\\Program Files\\Common Files\\Microsoft Shared\\VBA\\VBA6\\VBE6EXT.OLB", "Microsoft Visual Basic for Applications Extensibility 5.3"),
    ("MSForms", "{0D452EE1-E08F-101A-852E-02608C4D0BB4}", 2, 0, "C:\\Windows\\System32\\FM20.DLL", "Microsoft Forms 2.0 Object Library"),
    ("ADODB", "{B691E011-1797-432E-907A-4D8C69339129}", 6, 1, "C:\\Program Files\\Common Files\\System\\ado\\msado15.dll", "Microsoft ActiveX Data Objects 6.1 Library"),
    ("ADODB", "{2A75196C-D9EB-4129-B803-931327F72D5C}", 2, 8, "C:\\Program Files\\Common Files\\System\\ado\\msado28.tlb", "Microsoft ActiveX Data Objects 2.8 Library"),
    ("MSXML2", "{F5078F18-C551-11D3-89B9-0000F81FE221}", 6, 0, "C:\\Windows\\System32\\msxml6.dll", "Microsoft XML, v6.0"),
    ("MSHTML", "{3050F1C5-98B5-11CF-BB82-00AA00BDCE0B}", 4, 0, "C:\\Windows\\System32\\mshtml.tlb", "Microsoft HTML Object Library"),
    ("SHDocVw", "{EAB22AC0-30C1-11CF-A7EB-0000C05BAE0B}", 1, 1, "C:\\Windows\\System32\\ieframe.dll", "Microsoft Internet Controls"),
    ("Word", "{00020905-0000-0000-C000-000000000046}", 8, 7, "C:\\Program Files\\Microsoft Office\\root\\Office16\\MSWORD.OLB", "Microsoft Word 16.0 Object Library"),
    ("Outlook", "{00062FFF-0000-0000-C000-000000000046}", 9, 6, "C:\\Program Files\\Microsoft Office\\root\\Office16\\MSOUTL.OLB", "Microsoft Outlook 16.0 Object Library"),
    ("PowerPoint", "{91493440-5A91-11CF-8700-00AA0060263B}", 2, 12, "C:\\Program Files\\Microsoft Office\\root\\Office16\\MSPPT.OLB", "Microsoft PowerPoint 16.0 Object Library"),
];

/// The libraries of every project, which its file does not list.
const OWN_LIBRARIES: [(&str, &str, u32, u32, &str, &str); 2] = [
    ("VBA", "{000204EF-0000-0000-C000-000000000046}", 4, 2, "C:\\Program Files\\Common Files\\Microsoft Shared\\VBA\\VBA7.1\\VBE7.DLL", "Visual Basic For Applications"),
    ("Excel", "{00020813-0000-0000-C000-000000000046}", 1, 9, "C:\\Program Files\\Microsoft Office\\root\\Office16\\EXCEL.EXE", "Microsoft Excel 16.0 Object Library"),
];

const VERSION_LINES: &str = "VERSION 1.0 CLASS\r\nBEGIN\r\n  MultiUse = -1  'True\r\nEND\r\n";

/// A workbook's project as macros see it.
#[derive(Clone)]
pub(crate) struct OpenCode {
    /// The change since the file was opened that this was read from or written as.
    held: Option<Arc<[u8]>>,
    sheets: Vec<SheetId>,
    pub(super) project: Project,
    /// Its code cannot be seen.
    locked: bool,
    /// The number and the lines of each module.
    pub(super) units: Vec<Unit>,
    /// The modules of the workbook (`None`) and its sheets.
    documents: Vec<(String, Option<SheetId>)>,
    /// The forms whose design the last change changed, in lower case.
    redrawn: BTreeSet<String>,
}

#[derive(Clone)]
pub(super) struct Unit {
    pub(super) id: u32,
    pub(super) lines: Vec<String>,
    /// What `CodePane.SetSelection` chose.
    pub(super) chosen: [i32; 4],
    /// `CodePane.TopLine`.
    pub(super) top: i32,
    /// Changed since the workbook was saved.
    changed: bool,
    /// The design of a form, once a macro looked at it.
    design: RefCell<Option<Arc<FormFile>>>,
}

impl Unit {
    fn new(id: u32, changed: bool) -> Unit {
        Unit { id, lines: Vec::new(), chosen: [1; 4], top: 1, changed, design: RefCell::default() }
    }
}

/// A library that a project refers to.
struct Library {
    name: String,
    guid: String,
    major: u32,
    minor: u32,
    path: String,
    description: String,
    built_in: bool,
}

fn error(number: i32) -> AutoError {
    AutoError::excel(number, "Application-defined or object-defined error")
}

fn bad_call() -> AutoError {
    AutoError::excel(5, "Invalid procedure call or argument")
}

pub(super) fn unread(why: impl std::fmt::Display) -> AutoError {
    AutoError::not_modelled(format!("The macros of this workbook: {why}"), CODE)
}

pub(super) fn part(interface: &str, workbook: u64, place: CodePlace) -> AutoValue {
    AutoValue::Object(named(interface, workbook, place))
}

/// An event of an object of Office or of the VBA editor.
pub struct ObjectEvent {
    /// The object that a listener holds.
    pub source: ObjectRef,
    /// The interface of its events.
    pub interface: &'static str,
    /// The event.
    pub name: &'static str,
    /// The first arguments.
    pub about: Vec<ObjectRef>,
    /// How many Booleans follow. The last of them is CancelDefault.
    pub flags: usize,
}

fn named(interface: &str, workbook: u64, place: CodePlace) -> ObjectRef {
    let id = Descriptor::get().id_in("VBIDE", interface).expect("a type of VBIDE");
    ObjectRef::new(Descriptor::get().default_interface(id), ObjectKey::BookPart { workbook, part: BookPart::Code(place) })
}

pub(super) fn place(target: &ObjectRef) -> Result<(u64, &CodePlace), AutoError> {
    match &target.key {
        ObjectKey::BookPart { workbook, part: BookPart::Code(place) } => Ok((*workbook, place)),
        _ => Err(geometry::type_mismatch()),
    }
}

pub(super) fn module_id(target: &ObjectRef) -> Result<u32, AutoError> {
    match place(target)?.1 {
        CodePlace::Component(id) | CodePlace::Design(id) | CodePlace::Module(id) | CodePlace::Properties(id) | CodePlace::Property(id, _) | CodePlace::Pane(id)
        | CodePlace::Window(Some(id)) => Ok(*id),
        _ => Err(geometry::type_mismatch()),
    }
}

pub(super) fn given<'a>(call: &'a Call<'_>, at: usize) -> Option<&'a AutoValue> {
    Some(call.arg(at)).filter(|value| !matches!(value, AutoValue::Missing))
}

pub(super) fn text_of(call: &Call<'_>, at: usize) -> Result<String, AutoError> {
    given(call, at).ok_or_else(|| AutoError::excel(449, "Argument not optional"))?.as_text().ok_or_else(geometry::type_mismatch)
}

pub(super) fn number_of(call: &Call<'_>, at: usize) -> Result<i32, AutoError> {
    let value = geometry::integer(given(call, at).ok_or_else(|| AutoError::excel(449, "Argument not optional"))?)?;
    i32::try_from(value).map_err(|_| AutoError::excel(6, "Overflow"))
}

fn split(text: &str) -> Vec<String> {
    text.replace("\r\n", "\n").replace('\r', "\n").split('\n').map(str::to_owned).collect()
}

/// The path in a reference to a project: `*\CC:\Add-ins\Tools.xlam`, where the letter says of which kind the project is.
fn path_of(reference: &str) -> &str {
    reference.strip_prefix("*\\").and_then(|path| path.get(1..)).unwrap_or(reference)
}

fn file_of(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().unwrap_or(path)
}

/// The files of the projects to which the workbook's project refers.
fn referred_files(host: &crate::HostState) -> Vec<String> {
    let Ok(Some(part)) = host.vba_project(&calc_doc::VbaReadPolicy::default()) else { return Vec::new() };
    let Ok(project) = Project::read_bin_for_execution(&part.bytes, &calcvba_office::ReadLimits::default()) else { return Vec::new() };
    project.references.iter().filter_map(|own| match &own.kind {
        ReferenceKind::Project { absolute, .. } => Some(path_of(absolute).to_owned()),
        _ => None,
    }).collect()
}

/// The lines of text that is put into a module.
fn entered(text: &str) -> Vec<String> {
    let mut lines = split(text);
    module_text::tidy(&mut lines);
    lines
}

/// The project of macros in the workbook file `bytes`, as the file holds it.
pub fn macros_of_file(bytes: Vec<u8>) -> Option<Arc<[u8]>> {
    let document = calc_doc::open(Arc::new(calc_doc::MemorySource::new(bytes)), &calc_doc::OpenPolicy::default()).ok()?;
    let loaded = calc_doc::load(&document, &mut crate::value::IdAllocator::new()).ok()?;
    Some(loaded.vba_project(&calc_doc::VbaReadPolicy::default()).ok()??.bytes.into())
}

fn library(reference: &Reference) -> Library {
    let libid = match &reference.kind {
        ReferenceKind::Registered { libid } => libid.as_str(),
        ReferenceKind::Control { original, extended, .. } => original.as_deref().unwrap_or(extended),
        ReferenceKind::Project { absolute, .. } => {
            let path = path_of(absolute).to_owned();
            return Library {
                // Excel gives a project no version, whatever its file says.
                name: reference.name.clone(), guid: String::new(), major: 0, minor: 0, path,
                description: String::new(), built_in: false,
            };
        }
    };
    let fields: Vec<_> = libid.splitn(5, '#').collect();
    let field = |at: usize| fields.get(at).copied().unwrap_or_default();
    let (major, minor) = field(1).split_once('.').unwrap_or_default();
    let version = |text: &str| u32::from_str_radix(text, 16).unwrap_or(0);
    let guid = field(0).find('{').map_or_else(String::new, |at| field(0)[at..].to_uppercase());
    // A file may name an older version of Office than the one that opens it.
    let least = if guid == "{2DF8D04C-5BFA-101B-BDE5-00AA0044DE52}" { 8 } else { 0 };
    Library {
        name: reference.name.clone(),
        guid,
        major: version(major),
        minor: version(minor).max(least),
        path: field(3).to_owned(),
        description: field(4).to_owned(),
        built_in: false,
    }
}

/// `source` with the module's name in it.
fn renamed(source: &str, name: &str) -> String {
    let own = format!("Attribute VB_Name = \"{name}\"\r\n");
    let mut out = String::with_capacity(source.len());
    let mut found = false;
    for line in source.split_inclusive('\n') {
        if !found && line.trim_start().to_ascii_lowercase().starts_with("attribute vb_name") {
            found = true;
            out.push_str(&own);
        } else {
            out.push_str(line);
        }
    }
    if found { out } else { own + &out }
}

fn is_attribute(line: &str) -> bool {
    line.trim_start().get(..10).is_some_and(|start| start.eq_ignore_ascii_case("Attribute "))
}

fn set_attribute(source: &str, name: &str, value: bool) -> String {
    let key = format!("attribute {name} ").to_ascii_lowercase();
    source.split_inclusive('\n').map(|line| {
        if line.to_ascii_lowercase().starts_with(&key) { format!("Attribute {name} = {}\r\n", if value { "True" } else { "False" }) } else { line.to_owned() }
    }).collect()
}

impl OpenCode {
    /// The project of a workbook with the modules that its sheets have, and `before` for the numbers modules had.
    fn read(host: &crate::HostState, before: Option<&OpenCode>, next: &mut u32) -> Result<OpenCode, AutoError> {
        let held = host.vba_project.clone();
        let bytes = host.vba_project(&calc_doc::VbaReadPolicy::default()).map_err(unread)?;
        let mut locked = false;
        let mut project = match bytes {
            Some(part) => match Project::read_bin(&part.bytes) {
                Err(calcvba_office::Error::Locked) => {
                    locked = true;
                    Project::read_bin_for_execution(&part.bytes, &calcvba_office::ReadLimits::default())
                }
                read => read,
            },
            None => {
                let modules = [calc_doc::SourceModule { name: "ThisWorkbook", kind: calc_doc::SourceModuleKind::Workbook, source: "" }];
                Project::read_bin(&calc_doc::write_vba_project(&modules).map_err(unread)?)
            }
        }
        .map_err(unread)?;
        let sheets: Vec<_> = host.model().sheets().iter().map(|sheet| sheet.id()).collect();
        let mut names = host.vba_document_names().map_err(unread)?;
        // The modules of sheets that are gone.
        for (name, _) in names.extract_if(.., |(_, sheet)| sheet.is_some_and(|id| !sheets.contains(&id))) {
            let _ = project.remove_document(&name);
        }
        if !locked {
            let has = |project: &Project, name: &str| project.modules.iter().any(|module| module.name.eq_ignore_ascii_case(name));
            if !names.iter().any(|(_, sheet)| sheet.is_none()) {
                names.insert(0, ("ThisWorkbook".to_owned(), None));
            }
            if let Some((name, _)) = names.iter().find(|(name, sheet)| sheet.is_none() && !has(&project, name)) {
                project.add_workbook_document(name).map_err(unread)?;
            }
            let macros = macro_sheets(host);
            for sheet in host.model().sheets().iter().filter(|sheet| !macros.contains(&sheet.id())) {
                let chart = sheet.kind() == SheetKind::Chart;
                let own = names.iter().find(|(_, id)| *id == Some(sheet.id())).map(|(name, _)| name.clone());
                let name = own.clone().unwrap_or_else(|| {
                    let kind = if chart { "Chart" } else { "Sheet" };
                    let free = |name: &String| !has(&project, name) && !names.iter().any(|(own, _)| own.eq_ignore_ascii_case(name));
                    (1..).map(|number| format!("{kind}{number}")).find(free).unwrap_or_default()
                });
                if own.is_none() {
                    names.push((name.clone(), Some(sheet.id())));
                }
                if !has(&project, &name) {
                    project.add_worksheet_document(&name).map_err(unread)?;
                    if let Some(module) = project.modules.last_mut().filter(|_| chart) {
                        module.source = module.source.replace("00020820-", "00020821-");
                    }
                }
            }
        }
        let held_by = |name: &str| before.and_then(|own| own.find(name)).map(|at| before.expect("found in it").units[at].clone());
        let units = project.modules.iter().map(|module| {
            let mut unit = held_by(&module.name).unwrap_or_else(|| {
                *next += 1;
                Unit::new(*next, false)
            });
            unit.lines = module.code().lines().map(str::to_owned).collect();
            unit.changed &= held.is_some();
            unit.design.take();
            unit
        }).collect();
        Ok(OpenCode { held, sheets, project, locked, units, documents: names, redrawn: BTreeSet::new() })
    }

    /// Whether this is still the workbook's project.
    fn is_of(&self, host: &crate::HostState) -> bool {
        let same = match (&self.held, &host.vba_project) {
            (None, None) => true,
            (Some(own), Some(now)) => Arc::ptr_eq(own, now),
            _ => false,
        };
        same && host.model().sheets().iter().map(|sheet| sheet.id()).eq(self.sheets.iter().copied())
    }

    fn find(&self, name: &str) -> Option<usize> {
        self.project.modules.iter().position(|module| module.name.eq_ignore_ascii_case(name))
    }

    pub(super) fn at(&self, id: u32) -> Result<usize, AutoError> {
        self.units.iter().position(|unit| unit.id == id).ok_or(AutoError::Disconnected)
    }

    pub(super) fn module(&self, id: u32) -> Result<&Module, AutoError> {
        Ok(&self.project.modules[self.at(id)?])
    }

    fn lines(&self, id: u32) -> Result<Vec<&str>, AutoError> {
        Ok(self.units[self.at(id)?].lines.iter().map(String::as_str).collect())
    }

    pub(super) fn document(&self, sheet: Option<SheetId>) -> Option<&str> {
        self.documents.iter().find(|(_, own)| *own == sheet).map(|(name, _)| name.as_str())
    }

    fn sheet_of(&self, name: &str) -> Option<Option<SheetId>> {
        self.documents.iter().find(|(own, _)| own.eq_ignore_ascii_case(name)).map(|(_, sheet)| *sheet)
    }

    /// Whether a module or the project has the name; `own` is the module that may have it.
    fn taken(&self, name: &str, own: Option<usize>) -> bool {
        self.find(name).is_some_and(|at| Some(at) != own) || self.project.properties.name.eq_ignore_ascii_case(name)
    }

    fn free_name(&self, start: &str) -> String {
        (1..).map(|number| format!("{start}{number}")).find(|name| !self.taken(name, None)).unwrap_or_default()
    }

    /// Changes a module's lines, and its source with them.
    fn rewrite(&mut self, id: u32, change: impl FnOnce(&mut Vec<String>) -> Result<(), AutoError>) -> Result<(), AutoError> {
        let at = self.at(id)?;
        let mut lines = self.units[at].lines.clone();
        change(&mut lines)?;
        // The attributes of a file are not code.
        lines.retain(|line| !is_attribute(line));
        let mut code = String::with_capacity(lines.iter().map(|line| line.len() + 2).sum());
        for line in &lines {
            code.push_str(line);
            code.push_str("\r\n");
        }
        let (name, kind) = (self.project.modules[at].name.clone(), self.project.modules[at].kind);
        self.project.put_module(&name, kind, &code).map_err(unread)?;
        self.units[at].lines = lines;
        self.units[at].changed = true;
        Ok(())
    }

    pub(super) fn rename(&mut self, at: usize, name: &str) -> Result<(), AutoError> {
        if !module_text::valid_name(name) {
            return Err(error(50132));
        }
        if self.taken(name, Some(at)) {
            return Err(error(32813));
        }
        let module = &self.project.modules[at];
        // A module that differs from its name in case only keeps it.
        if module.name.eq_ignore_ascii_case(name) {
            return Ok(());
        }
        let was = module.name.clone();
        self.project.rename_module(&was, name).map_err(unread)?;
        if self.project.modules[at].kind == ModuleKind::Form {
            self.redrawn.insert(name.to_ascii_lowercase());
            self.units[at].design.take();
        }
        if let Some(own) = self.documents.iter_mut().find(|(own, _)| own.eq_ignore_ascii_case(&was)) {
            own.0 = name.to_owned();
        }
        Ok(())
    }

    /// The design of a form.
    pub(super) fn design(&self, id: u32) -> Result<Arc<FormFile>, AutoError> {
        let at = self.at(id)?;
        if let Some(own) = self.units[at].design.borrow().clone() {
            return Ok(own);
        }
        let (frm, frx) = self.project.form_files(&self.project.modules[at].name).map_err(unread)?;
        let own = Arc::new(FormFile::open(frm.as_bytes(), &frx, true).map_err(unread)?);
        *self.units[at].design.borrow_mut() = Some(own.clone());
        Ok(own)
    }

    pub(super) fn keep_design(&mut self, id: u32, file: FormFile) -> Result<(), AutoError> {
        let at = self.at(id)?;
        let name = self.project.modules[at].name.clone();
        let (_, frx) = file.encode().map_err(unread)?;
        self.project.put_form(&name, &file.header.text(), &frx).map_err(unread)?;
        self.units[at].changed = true;
        *self.units[at].design.borrow_mut() = Some(Arc::new(file));
        self.redrawn.insert(name.to_ascii_lowercase());
        Ok(())
    }

    /// A new form with this name, and the library that its controls are from.
    fn add_form(&mut self, id: u32, name: &str, frm: &str, frx: &[u8]) -> Result<(), AutoError> {
        self.project.put_form(name, frm, frx).map_err(unread)?;
        let own = self.project.modules.last().ok_or(AutoError::Disconnected)?;
        let mut unit = Unit::new(id, true);
        unit.lines = own.code().lines().map(str::to_owned).collect();
        self.units.push(unit);
        self.redrawn.insert(name.to_ascii_lowercase());
        let forms = LIBRARIES.iter().find(|(name, ..)| *name == "MSForms").expect("in the list");
        if !self.libraries().iter().any(|own| own.name.eq_ignore_ascii_case(forms.0)) {
            self.refer_to(forms);
        }
        Ok(())
    }

    fn refer_to(&mut self, (name, guid, major, minor, path, description): &(&str, &str, u32, u32, &str, &str)) {
        let libid = format!("*\\G{guid}#{major:x}.{minor:x}#0#{path}#{description}");
        self.project.references.push(Reference { name: (*name).to_owned(), kind: ReferenceKind::Registered { libid } });
    }

    fn libraries(&self) -> Vec<Library> {
        let own = OWN_LIBRARIES.iter().map(|(name, guid, major, minor, path, description)| Library {
            name: (*name).into(), guid: (*guid).into(), major: *major, minor: *minor, path: (*path).into(), description: (*description).into(), built_in: true,
        });
        let listed = self.project.references.iter().map(library).filter(|own| !OWN_LIBRARIES.iter().any(|(_, guid, ..)| own.guid == *guid));
        own.chain(listed).collect()
    }
}

/// The parameters of an event as a procedure declares them.
fn parameters(member: &Member) -> String {
    use calc_object_model::descriptor::TypeRef;
    fn word(kind: &TypeRef) -> (String, bool) {
        match kind {
            TypeRef::Pointer(inner) => match word(inner) {
                (word, true) => (word, true),
                (word, false) => (word, false),
            },
            TypeRef::Base(name) => (
                match name.as_str() {
                    "BOOL" => "Boolean",
                    "BSTR" => "String",
                    "I2" => "Integer",
                    "I4" | "INT" => "Long",
                    "R8" => "Double",
                    "VARIANT" => "Variant",
                    other => other,
                }
                .to_owned(),
                false,
            ),
            TypeRef::Named(name) if name.starts_with('I') && ["IDispatch", "IUnknown"].contains(&name.as_str()) => ("Object".to_owned(), true),
            TypeRef::Named(name) => (name.rsplit('.').next().unwrap_or(name).trim_start_matches('_').to_owned(), true),
            TypeRef::Enum { name, .. } | TypeRef::Alias { name, .. } | TypeRef::Record(name) => (name.clone(), false),
            TypeRef::SafeArray(inner) => (word(inner).0 + "()", false),
        }
    }
    member.arguments().map(|own| {
        let kind = TypeRef::parse(&own.ty);
        let (word, object) = word(&kind);
        let by_ref = matches!(kind, TypeRef::Pointer(_)) && !object;
        format!("{}{} As {word}", if by_ref { "" } else { "ByVal " }, own.name.as_deref().unwrap_or("Value"))
    }).collect::<Vec<_>>().join(", ")
}

impl WorkbookAutomation {
    /// Refuses where the person has not allowed it.
    pub(super) fn may_reach_code(&self) -> Result<(), AutoError> {
        let unguarded = self.policy.level() == calc_object_model::policy::MacroSecurity::Unguarded && !self.host.runs_guarded();
        if unguarded && self.runtime().app.macro_code_access.get() {
            Ok(())
        } else {
            Err(AutoError::excel(1004, "Programmatic access to Visual Basic Project is not trusted"))
        }
    }

    /// Whether code that the caller writes into `target`, a workbook, runs there Unguarded.
    pub(super) fn runs_code_written_into(&self, target: &ObjectRef) -> bool {
        let ObjectKey::Workbook(id) = target.key else { return false };
        if self.may_reach_code().is_err() {
            return false;
        }
        if self.workbook_identity().is_ok_and(|own| own != id) {
            return self.runtime().automation_of(id).is_some_and(|other| other.runs_code_written_into(target));
        }
        let mut has_project = true;
        let read = self.with_target(target, |access, _| {
            if let Access::Session(session, _) = access {
                has_project = session.host().has_vba_project();
            }
            Ok(AutoValue::Empty)
        });
        // The first code of a workbook without macros runs as the caller does (`Factory::changed_project`).
        read.is_ok() && (!has_project || self.runtime().code_is_written(id) || self.factory().is_ok_and(|factory| factory.runs_unguarded(id)))
    }

    /// The name of a sheet's or the workbook's module, once a macro looked at the project.
    pub(super) fn seen_code_name(&self, workbook: u64, sheet: Option<SheetId>) -> Option<String> {
        self.runtime().app.macro_code.borrow().get(&workbook)?.document(sheet).map(str::to_owned)
    }

    pub(super) fn code<T>(&self, target: &ObjectRef, read: impl FnOnce(&OpenCode) -> Result<T, AutoError>) -> Result<T, AutoError> {
        self.may_reach_code()?;
        let (workbook, _) = place(target)?;
        let runtime = self.runtime();
        self.with_target(target, |access, _| {
            let Access::Session(session, _) = access else {
                return Err(AutoError::not_modelled("Workbook.VBProject inside a worksheet function", CODE));
            };
            let host = session.host();
            let mut open = runtime.app.macro_code.borrow_mut();
            if !open.get(&workbook).is_some_and(|own| own.is_of(host)) {
                let mut next = runtime.app.next_module.get();
                let code = OpenCode::read(host, open.get(&workbook), &mut next)?;
                runtime.app.next_module.set(next);
                open.insert(workbook, code);
            }
            Ok(AutoValue::Empty)
        })?;
        let open = runtime.app.macro_code.borrow();
        read(open.get(&workbook).ok_or(AutoError::Disconnected)?)
    }

    /// Reads what a project that is locked does not show.
    pub(super) fn seen<T>(&self, target: &ObjectRef, read: impl FnOnce(&OpenCode) -> Result<T, AutoError>) -> Result<T, AutoError> {
        self.code(target, |code| {
            if code.locked {
                return Err(AutoError::excel(50289, "Can't perform operation since the project is protected"));
            }
            read(code)
        })
    }

    /// Changes the project and the workbook with it; where the change fails neither is changed.
    pub(super) fn change<T>(&self, target: &ObjectRef, change: impl FnOnce(&mut OpenCode) -> Result<T, AutoError>) -> Result<T, AutoError> {
        let mut code = self.seen(target, |code| Ok(code.clone()))?;
        code.redrawn.clear();
        let answer = change(&mut code)?;
        let bytes: Arc<[u8]> = code.project.to_bin().map_err(unread)?.into();
        let mut written = false;
        self.with_write(|session| {
            written = !session.host().has_vba_project();
            session.set_vba_project_with(bytes.clone(), &code.documents);
            Ok(AutoValue::Empty)
        })?;
        code.held = Some(bytes);
        let workbook = place(target)?.0;
        let runtime = self.runtime();
        self.note_changed_modules(workbook, runtime.app.macro_code.borrow().get(&workbook), &code, written);
        runtime.app.macro_code.borrow_mut().insert(workbook, code);
        Ok(answer)
    }

    fn note_changed_modules(&self, workbook: u64, before: Option<&OpenCode>, now: &OpenCode, written: bool) {
        let runtime = self.runtime();
        let mut changed = runtime.app.changed_code.borrow_mut();
        let changed = changed.entry(workbook).or_default();
        let old: &[calcvba_office::Module] = before.map_or(&[], |code| &code.project.modules);
        let new = &now.project.modules;
        let same = |one: &calcvba_office::Module, other: &calcvba_office::Module| one.name == other.name && one.source == other.source;
        let gone = old.iter().filter(|module| !new.iter().any(|own| same(own, module)));
        for module in new.iter().filter(|module| !old.iter().any(|own| same(own, module))).chain(gone) {
            changed.modules.insert(module.name.to_ascii_lowercase());
            changed.events |= module.kind != ModuleKind::Standard;
        }
        // A form's design is no part of its source.
        changed.modules.extend(now.redrawn.iter().cloned());
        changed.events |= !now.redrawn.is_empty();
        if !now.redrawn.is_empty() {
            // The module that makes forms knows their names.
            changed.modules.insert("calcformsworkbooklifetime".to_owned());
        }
        changed.revision += 1;
        changed.written |= written;
        changed.waits = true;
        runtime.app.code_waits.set(true);
    }

    /// The member of a collection that an index or a name asks for.
    pub(super) fn picked(call: &Call<'_>, names: &[String]) -> Result<usize, AutoError> {
        let missing = || AutoError::excel(9, "Subscript out of range");
        match call.arg(0) {
            AutoValue::Text(name) => {
                let name = name.to_string_lossy();
                names.iter().position(|own| own.eq_ignore_ascii_case(&name)).ok_or_else(missing)
            }
            index => usize::try_from(geometry::integer(index)?).ok().and_then(|at| at.checked_sub(1)).filter(|at| *at < names.len()).ok_or_else(missing),
        }
    }

    /// The open workbooks, whose projects the editor shows.
    pub(super) fn coded_books(&self) -> Result<Vec<u64>, AutoError> {
        Ok(self.open_books()?.iter().map(|book| book.id).collect())
    }

    fn module_added(&self, target: &ObjectRef, name: String, kind: ModuleKind, source: Option<String>) -> Reply {
        let id = self.change(target, |code| {
            code.project.put_module(&name, kind, "").map_err(unread)?;
            let id = self.new_module();
            let mut unit = Unit::new(id, true);
            if let Some(source) = source && let Some(module) = code.project.modules.last_mut() {
                // What only a file of the editor lacks: the class identity.
                let base = module.source.lines().find(|line| line.starts_with("Attribute VB_Base")).map(str::to_owned);
                let mut text = renamed(&source, &name);
                if let Some(base) = base.filter(|_| !text.contains("Attribute VB_Base")) && let Some(end) = text.find('\n') {
                    text.insert_str(end + 1, &(base + "\r\n"));
                }
                module.source = text;
                unit.lines = module.code().lines().map(str::to_owned).collect();
            }
            code.units.push(unit);
            Ok(id)
        })?;
        Ok(part("VBComponent", place(target)?.0, CodePlace::Component(id)))
    }

    fn new_module(&self) -> u32 {
        let runtime = self.runtime();
        let id = runtime.app.next_module.get() + 1;
        runtime.app.next_module.set(id);
        id
    }

    fn form_added(&self, target: &ObjectRef, name: &str, file: &FormFile) -> Reply {
        let id = self.change(target, |code| {
            let id = self.new_module();
            let (_, frx) = file.encode().map_err(unread)?;
            code.add_form(id, name, &file.header.text(), &frx)?;
            Ok(id)
        })?;
        Ok(part("VBComponent", place(target)?.0, CodePlace::Component(id)))
    }

    fn add_component(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let (start, kind) = match number_of(call, 0)? {
            1 => ("Module", ModuleKind::Standard),
            2 => ("Class", ModuleKind::Class),
            3 => {
                let name = self.seen(target, |code| Ok(code.free_name("UserForm")))?;
                let form = calcforms_designer::blank(&name, 240.0, 180.0).map_err(unread)?;
                return self.form_added(target, &name, &form);
            }
            _ => return Err(AutoError::excel(440, "Automation error")),
        };
        let name = self.seen(target, |code| Ok(code.free_name(start)))?;
        self.module_added(target, name, kind, None)
    }

    fn import_component(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.may_reach_code()?;
        let text = self.code_file(&text_of(call, 0)?)?;
        let first = text.lines().next().unwrap_or("").trim().to_ascii_uppercase();
        if first.starts_with("VERSION 5") {
            return self.import_form(target, &text_of(call, 0)?);
        }
        let kind = if first.starts_with("VERSION ") { ModuleKind::Class } else { ModuleKind::Standard };
        let start = if kind == ModuleKind::Class { text.find("Attribute VB_").ok_or_else(bad_call)? } else { 0 };
        let mut source: String = text[start..].lines().flat_map(|line| [line, "\r\n"]).collect();
        // A document's class becomes an ordinary one.
        if kind == ModuleKind::Class && source.contains("VB_PredeclaredId = True") && source.contains("VB_Exposed = True") {
            source = set_attribute(&set_attribute(&source, "VB_PredeclaredId", false), "VB_Exposed", false);
        }
        let wanted = source.lines().find_map(|line| line.strip_prefix("Attribute VB_Name = \"")?.strip_suffix('"')).map(str::to_owned);
        let name = self.seen(target, |code| {
            Ok(match wanted {
                Some(name) if module_text::valid_name(&name) => if code.taken(&name, None) { code.free_name(&name) } else { name },
                _ => code.free_name(if kind == ModuleKind::Class { "Class" } else { "Module" }),
            })
        })?;
        self.module_added(target, name, kind, Some(source))
    }

    /// A `.frm` file, with the `.frx` beside it that it names.
    fn import_form(&self, target: &ObjectRef, path: &str) -> Reply {
        let read = |path: &str| self.read_file(&self.full_path(path)).and_then(Result::ok).ok_or_else(|| AutoError::excel(53, "File not found"));
        let frm = read(path)?;
        let text = module_text::western(&frm);
        let blob = text.lines().find_map(|line| line.trim().strip_prefix("OleObjectBlob")).and_then(|line| line.split('"').nth(1));
        let folder = path.rfind(['\\', '/']).map_or("", |at| &path[..=at]);
        let frx = read(&format!("{folder}{}", blob.ok_or_else(bad_call)?))?;
        let file = FormFile::open(&frm, &frx, false).map_err(unread)?;
        let own = file.header.name.clone();
        // Unlike a module, a form does not take another name.
        if self.seen(target, |code| Ok(code.taken(&own, None)))? {
            let log = self.full_path(path);
            let log = log.rfind('.').map_or(log.as_str(), |at| &log[..at]);
            return Err(AutoError::excel(60061, format!("Errors during load. Refer to '{log}.log' for details")));
        }
        self.form_added(target, &own, &file)
    }

    /// The text of a file with code.
    fn code_file(&self, path: &str) -> Result<String, AutoError> {
        let missing = || AutoError::excel(53, "File not found");
        let bytes = self.read_file(&self.full_path(path)).ok_or_else(|| AutoError::not_modelled("reading a file from a macro", CODE))?.map_err(|_| missing())?;
        Ok(match std::str::from_utf8(&bytes) {
            Ok(text) => text.trim_start_matches('\u{feff}').to_owned(),
            Err(_) => module_text::western(&bytes),
        })
    }

    fn export_component(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let id = module_id(target)?;
        let path = text_of(call, 0)?;
        let form = self.seen(target, |code| Ok(if code.module(id)?.kind == ModuleKind::Form { Some(code.project.form_files(&code.module(id)?.name).map_err(unread)?) } else { None }))?;
        if let Some((text, frx)) = form {
            // The file with the design stands beside it, under the same name.
            let start = path.rfind(['\\', '/']).map_or(0, |at| at + 1);
            let stem = &path[..path[start..].rfind('.').map_or(path.len(), |at| start + at)];
            let lines = text.split_inclusive('\n').map(|line| {
                if line.trim_start().starts_with("OleObjectBlob") {
                    format!("   OleObjectBlob   =   \"{}.frx\":0000\r\n", &stem[start..])
                } else {
                    line.to_owned()
                }
            });
            self.host.write_file(&self.full_path(&path), &calc_func::windows_1252(&lines.collect::<String>()))?;
            self.host.write_file(&self.full_path(&format!("{stem}.frx")), &frx)?;
            return Ok(AutoValue::Empty);
        }
        let text = self.seen(target, |code| {
            let module = code.module(id)?;
            Ok(match module.kind {
                ModuleKind::Standard => module.source.clone(),
                _ => {
                    let own = ["Attribute VB_Base", "Attribute VB_TemplateDerived", "Attribute VB_Customizable"];
                    let lines = module.source.split_inclusive('\n').filter(|line| !own.iter().any(|name| line.starts_with(name)));
                    std::iter::once(VERSION_LINES).chain(lines).collect()
                }
            })
        })?;
        self.host.write_file(&self.full_path(&path), &calc_func::windows_1252(&text))?;
        Ok(AutoValue::Empty)
    }

    fn remove_component(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let AutoValue::Object(component) = call.arg(0) else { return Err(geometry::type_mismatch()) };
        if place(component)?.0 != place(target)?.0 {
            return Err(bad_call());
        }
        let id = module_id(component)?;
        self.change(target, |code| {
            let at = code.at(id)?;
            if code.project.modules[at].kind == ModuleKind::Document {
                return Err(bad_call());
            }
            let (name, form) = (code.project.modules[at].name.clone(), code.project.modules[at].kind == ModuleKind::Form);
            code.project.remove_module(&name).map_err(unread)?;
            if form {
                code.redrawn.insert(name.to_ascii_lowercase());
            }
            code.units.remove(at);
            Ok(AutoValue::Empty)
        })
    }

    fn code_lines<T>(&self, target: &ObjectRef, read: impl FnOnce(&[&str]) -> Result<T, AutoError>) -> Result<T, AutoError> {
        let id = module_id(target)?;
        self.seen(target, |code| read(&code.lines(id)?))
    }

    fn change_lines(&self, target: &ObjectRef, change: impl FnOnce(&mut Vec<String>) -> Result<(), AutoError>) -> Reply {
        let id = module_id(target)?;
        self.change(target, |code| code.rewrite(id, change))?;
        Ok(AutoValue::Empty)
    }

    /// Text goes in after the declarations.
    fn add_code(&self, target: &ObjectRef, text: &str) -> Reply {
        let mut added: Vec<_> = text.lines().filter(|line| !is_attribute(line)).map(str::to_owned).collect();
        module_text::tidy(&mut added);
        if added.is_empty() {
            return self.code_lines(target, |_| Ok(AutoValue::Empty));
        }
        self.change_lines(target, |lines| {
            let at = module_text::declarations(&lines.iter().map(String::as_str).collect::<Vec<_>>());
            lines.splice(at..at, added);
            Ok(())
        })
    }

    fn procedure<T>(&self, target: &ObjectRef, call: &Call<'_>, read: impl FnOnce(&Procedure) -> T) -> Result<T, AutoError> {
        let (name, kind) = (text_of(call, 0)?, number_of(call, 1)?);
        self.code_lines(target, |lines| {
            let found = module_text::procedures(lines);
            let own = found.iter().find(|own| own.kind as i32 == kind && own.name.eq_ignore_ascii_case(&name));
            own.map(read).ok_or_else(|| AutoError::excel(35, "Sub or Function not defined"))
        })
    }

    fn create_event(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let (event, object) = (text_of(call, 0)?, text_of(call, 1)?);
        let id = module_id(target)?;
        let interface = self.seen(target, |code| {
            let module = code.module(id)?;
            Ok(match (module.kind, code.sheet_of(&module.name)) {
                (ModuleKind::Document, Some(None)) if object.eq_ignore_ascii_case("Workbook") => Some(("Workbook", "WorkbookEvents")),
                (ModuleKind::Document, Some(Some(_))) if object.eq_ignore_ascii_case("Worksheet") => Some(("Worksheet", "DocEvents")),
                (ModuleKind::Document, Some(Some(_))) if object.eq_ignore_ascii_case("Chart") => Some(("Chart", "ChartEvents")),
                (ModuleKind::Class, _) if object.eq_ignore_ascii_case("Class") => Some(("Class", "")),
                _ => None,
            })
        })?;
        let (object, events) = interface.ok_or_else(|| error(57017))?;
        let unknown = || AutoError::excel(440, "Automation error");
        let (event, given) = if events.is_empty() {
            let own = ["Initialize", "Terminate"].into_iter().find(|own| own.eq_ignore_ascii_case(&event)).ok_or_else(unknown)?;
            (own.to_owned(), String::new())
        } else {
            let descriptor = Descriptor::get();
            let member = descriptor.id(events).and_then(|id| descriptor.members(id).into_iter().find(|member| member.name.eq_ignore_ascii_case(&event)));
            let member = member.ok_or_else(unknown)?;
            (member.name.clone(), parameters(member))
        };
        let mut line = 0;
        self.change_lines(target, |lines| {
            let at = module_text::declarations(&lines.iter().map(String::as_str).collect::<Vec<_>>());
            let mut added = vec![format!("Private Sub {object}_{event}({given})"), String::new(), "End Sub".to_owned()];
            line = at + 1;
            if at > 0 {
                added.insert(0, String::new());
                line += 1;
            }
            if at < lines.len() && !lines[at].trim().is_empty() {
                added.push(String::new());
            }
            lines.splice(at..at, added);
            Ok(())
        })?;
        Ok(AutoValue::I4(line as i32))
    }

    fn find_code(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let text = text_of(call, 0)?;
        let [line, column, end_line, end_column] = [1, 2, 3, 4].map(|at| number_of(call, at));
        let flag = |at: usize| given(call, at).map_or(Ok(false), geometry::boolean);
        let how = Sought { whole_word: flag(5)?, match_case: flag(6)?, pattern: flag(7)? };
        let (from, to) = ((line?, column?), (end_line?, end_column?));
        let found = self.code_lines(target, |lines| Ok(module_text::find(lines, &text, from, to, how)))?;
        if let Some(found) = found {
            let places = [found.line, found.column, found.end_line, found.end_column];
            *self.runtime().app.changed_arguments.borrow_mut() = places.iter().enumerate().map(|(at, value)| (at + 1, AutoValue::I4(*value as i32))).collect();
        }
        Ok(AutoValue::Bool(found.is_some()))
    }

    /// The object that a module of the workbook or a sheet belongs to.
    fn document_object(&self, target: &ObjectRef) -> Result<Option<ObjectRef>, AutoError> {
        let (workbook, id) = (place(target)?.0, module_id(target)?);
        let sheet = self.seen(target, |code| {
            let module = code.module(id)?;
            Ok(if module.kind == ModuleKind::Document { code.sheet_of(&module.name) } else { None })
        })?;
        Ok(match sheet {
            None => None,
            Some(None) => Some(object("Workbook", ObjectKey::Workbook(workbook))),
            Some(Some(sheet)) => {
                let AutoValue::Object(own) = self.with_target(target, |_, meta| Self::project_sheet(meta, sheet))? else { return Ok(None) };
                Some(own)
            }
        })
    }

    fn property_names(&self, target: &ObjectRef) -> Result<Vec<String>, AutoError> {
        let id = module_id(target)?;
        self.seen(target, |code| {
            let module = code.module(id)?;
            let names = match (module.kind, code.sheet_of(&module.name)) {
                (ModuleKind::Document, Some(None)) => BOOK_PROPERTIES,
                (ModuleKind::Document, _) => SHEET_PROPERTIES,
                (ModuleKind::Class, _) => "Name Instancing",
                (ModuleKind::Form, _) => super::form_design::FORM_PROPERTIES,
                _ => "Name",
            };
            Ok(names.split_ascii_whitespace().map(str::to_owned).collect())
        })
    }

    pub(super) fn is_form(&self, target: &ObjectRef) -> Result<bool, AutoError> {
        let id = module_id(target)?;
        self.seen(target, |code| Ok(code.module(id)?.kind == ModuleKind::Form))
    }

    fn property_value(&self, target: &ObjectRef) -> Reply {
        let CodePlace::Property(id, name) = place(target)?.1 else { return Err(geometry::type_mismatch()) };
        if let Some(own) = self.document_object(target)? && !name.ends_with("CodeName") {
            return self.invoke_named(&own, name, InvokeKind::Get, &[]);
        }
        if self.is_form(target)? {
            return self.form_property(place(target)?.0, *id, name);
        }
        self.seen(target, |code| {
            let module = code.module(*id)?;
            Ok(if name == "Instancing" {
                AutoValue::I4(if module.attribute("VB_Exposed") == Some("True") { 2 } else { 1 })
            } else {
                AutoValue::text(&module.name)
            })
        })
    }

    fn set_property(&self, target: &ObjectRef, value: &AutoValue) -> Reply {
        let CodePlace::Property(id, name) = place(target)?.1 else { return Err(geometry::type_mismatch()) };
        if let Some(own) = self.document_object(target)? && !name.ends_with("CodeName") {
            return self.invoke_named(&own, name, InvokeKind::Put, std::slice::from_ref(value));
        }
        if self.is_form(target)? {
            return self.set_form_property(place(target)?.0, *id, name, value);
        }
        if name == "Instancing" {
            let exposed = match geometry::integer(value)? {
                1 => false,
                2 => true,
                _ => return Err(bad_call()),
            };
            return self.change(target, |code| {
                let at = code.at(*id)?;
                let module = &mut code.project.modules[at];
                module.source = set_attribute(&module.source, "VB_Exposed", exposed);
                Ok(AutoValue::Empty)
            });
        }
        let name = value.as_text().ok_or_else(geometry::type_mismatch)?;
        self.change(target, |code| code.rename(code.at(*id)?, &name))?;
        Ok(AutoValue::Empty)
    }

    fn library_of<T>(&self, target: &ObjectRef, read: impl FnOnce(Library) -> T) -> Result<T, AutoError> {
        let CodePlace::Reference(name) = place(target)?.1 else { return Err(geometry::type_mismatch()) };
        self.seen(target, |code| code.libraries().into_iter().find(|own| own.name == *name).map(read).ok_or(AutoError::Disconnected))
    }

    fn add_library(&self, target: &ObjectRef, own: &(&str, &str, u32, u32, &str, &str)) -> Reply {
        let name = own.0;
        self.change(target, |code| {
            if code.libraries().iter().any(|own| own.name.eq_ignore_ascii_case(name)) {
                return Err(AutoError::excel(32813, "Name conflicts with existing module, project, or object library"));
            }
            code.refer_to(own);
            Ok(())
        })?;
        self.reference_added(target, name)
    }

    /// A reference to the macros of the workbook file `path`.
    fn add_project(&self, target: &ObjectRef, path: &str) -> Reply {
        let Some(Ok(bytes)) = self.read_file(path) else { return Err(AutoError::excel(48, "Error in loading DLL")) };
        let Some(bytes) = macros_of_file(bytes) else {
            return Err(AutoError::not_modelled("References.AddFromFile of a library that DNA Calc does not know", CODE));
        };
        let other = Project::read_bin_for_execution(&bytes, &calcvba_office::ReadLimits::default()).map_err(unread)?;
        let name = other.properties.name;
        self.change(target, |code| {
            if code.project.properties.name.eq_ignore_ascii_case(&name) || code.find(&name).is_some()
                || code.libraries().iter().any(|own| own.name.eq_ignore_ascii_case(&name))
            {
                return Err(AutoError::excel(32813, "Name conflicts with existing module, project, or object library"));
            }
            let file = format!("*\\C{path}");
            code.project.references.push(Reference {
                name: name.clone(),
                kind: ReferenceKind::Project {
                    absolute: file.clone(), relative: file, major: other.properties.version_major, minor: other.properties.version_minor,
                },
            });
            Ok(())
        })?;
        // Excel opens the file that is referred to, and the workbook that was active stays so.
        self.open_beside(path)?;
        self.reference_added(target, &name)
    }

    /// Opens the file `path`, if it is not open, and leaves the active workbook as it is.
    fn open_beside(&self, path: &str) -> Result<(), AutoError> {
        if !matches!(self.locate_book(file_of(path)), Ok(BookTarget::Closed)) {
            return Ok(());
        }
        let runtime = self.runtime();
        let before = runtime.active_workbook();
        let books = self.invoke_named(&self.application(), "Workbooks", InvokeKind::Get, &[])?;
        let AutoValue::Object(books) = books else { return Err(AutoError::Disconnected) };
        // The workbook that refers to it may be lent to this call, so its changed macros can't start anew yet.
        let waits = runtime.app.code_waits.replace(false);
        let opened = self.invoke_named(&books, "Open", InvokeKind::Method, &[AutoValue::text(path)]);
        runtime.app.code_waits.set(waits || runtime.app.code_waits.get());
        opened?;
        if let Some(before) = before.filter(|before| runtime.active_workbook() != Some(*before)) {
            runtime.activate_workbook(before);
        }
        Ok(())
    }

    /// Opens the workbooks to whose macros those of workbook `id`, just opened, refer. One that is no longer where the reference
    /// says opens at the first call of its macros (Excel 16.0.20729).
    pub(super) fn open_referred(&self, id: u64) {
        let session = self.runtime().session_of(id);
        let files = session.and_then(|session| session.try_borrow().ok().map(|session| referred_files(session.host()))).unwrap_or_default();
        for path in files {
            if self.host.workbook_files().is_some_and(|files| files.exists(&path)) {
                // A file that does not open leaves the reference broken, and no error.
                let _ = self.open_beside(&path);
            }
        }
    }

    /// Whether the macros of another open workbook refer to those of the workbook `id`, whose file is named `name`.
    pub(super) fn code_is_referred_to(&self, id: u64, name: &str) -> bool {
        let runtime = self.runtime();
        let ask = |id: u64, ask: &dyn Fn(&crate::HostState) -> bool| {
            if self.metadata().is_ok_and(|own| own.workbook == id)
                && let Some(answer) = self.with_lent_session(|session| ask(session.host()))
            {
                return answer;
            }
            runtime.session_of(id).is_some_and(|session| session.try_borrow().is_ok_and(|session| ask(session.host())))
        };
        let refers = |host: &crate::HostState| referred_files(host).iter().any(|path| file_of(path).eq_ignore_ascii_case(name));
        ask(id, &|host| host.has_vba_project()) && runtime.open_workbook_ids().into_iter().any(|other| other != id && ask(other, &refers))
    }

    /// The new reference `name`, of which the listeners of `ReferencesEvents` hear.
    fn reference_added(&self, target: &ObjectRef, name: &str) -> Reply {
        let workbook = place(target)?.0;
        self.runtime().tell_of(workbook, crate::DocumentEvent::Reference { workbook, name: name.to_owned(), added: true });
        Ok(part("Reference", workbook, CodePlace::Reference(name.to_owned())))
    }

    /// Who hears of `event`, a [`DocumentEvent::is_of_office`](crate::DocumentEvent::is_of_office), and with what.
    pub fn object_events(&self, event: &crate::DocumentEvent) -> Vec<ObjectEvent> {
        match event {
            crate::DocumentEvent::Reference { workbook, name, added } => vec![ObjectEvent {
                source: named("ReferencesEvents", *workbook, CodePlace::ReferencesEvents),
                interface: "_dispReferencesEvents",
                name: if *added { "ItemAdded" } else { "ItemRemoved" },
                about: vec![named("Reference", *workbook, CodePlace::Reference(name.clone()))],
                flags: 0,
            }],
            crate::DocumentEvent::BarPressed { control, .. } => {
                let Some((pressed, _, heard)) = self.runtime().command_bars.listeners(*control) else { return Vec::new() };
                let button = Descriptor::get().ty(pressed.interface).name == "_CommandBarButton";
                let (interface, name, flags) =
                    if button { ("_CommandBarButtonEvents", "Click", 1) } else { ("_CommandBarComboBoxEvents", "Change", 0) };
                heard.into_iter().map(|own| ObjectEvent {
                    source: ObjectRef::new(pressed.interface, ObjectKey::Host(own)), interface, name, about: vec![pressed.clone()], flags,
                }).collect()
            }
            _ => Vec::new(),
        }
    }

    /// Whether the project or library `own` is not there. DNA Calc has the libraries that it knows itself.
    fn is_missing(&self, own: &Library) -> bool {
        let there = |file: &str| self.host.workbook_files().is_some_and(|files| files.exists(file))
            || !matches!(self.locate_book(file.rsplit(['\\', '/']).next().unwrap_or(file)), Ok(BookTarget::Closed) | Err(_));
        own.guid.is_empty() && !there(&own.path)
    }

    fn remove_library(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let AutoValue::Object(own) = call.arg(0) else { return Err(geometry::type_mismatch()) };
        let CodePlace::Reference(name) = place(own)?.1 else { return Err(geometry::type_mismatch()) };
        if OWN_LIBRARIES.iter().any(|(own, ..)| own == name) {
            return Err(AutoError::excel(57101, "Can't remove default reference"));
        }
        if self.code(target, |code| Ok(code.libraries().iter().any(|own| own.name == *name)))? {
            let workbook = place(target)?.0;
            self.runtime().tell_of(workbook, crate::DocumentEvent::Reference { workbook, name: name.clone(), added: false });
        }
        self.change(target, |code| {
            code.project.references.retain(|own| own.name != *name);
            Ok(AutoValue::Empty)
        })
    }

    pub(super) fn register_macro_code(handlers: &mut Handlers<Self>) {
        Self::register_form_design(handlers);
        Self::register_macro_editor(handlers);
        use CodePlace as P;
        use InvokeKind::{Get, Method, Put};
        handlers.on("Workbook", "VBProject", Get, |m, t, c| {
            no_args(c)?;
            let project = m.with_target(t, |_, meta| {
                m.may_reach_code()?;
                Ok(part("VBProject", meta.workbook, P::Project))
            })?;
            // From here on the sheets have code names.
            if let AutoValue::Object(own) = &project {
                m.code(own, |_| Ok(()))?;
            }
            Ok(project)
        });
        handlers.on("Application", "VBE", Get, |m, t, c| {
            no_args(c)?;
            m.with_app_target(t, |book| {
                m.may_reach_code()?;
                Ok(part("VBE", m.active_book_id(book.map_or(0, |book| book.workbook))?, P::Editor))
            })
        });

        // Ways from one object to the next.
        type Way = (&'static str, &'static str, Handler<WorkbookAutomation>);
        macro_rules! way {
            ($class:literal, $member:literal, $to:literal, |$t:ident| $place:expr) => {
                ($class, $member, |m, t, c| {
                    no_args(c)?;
                    let $t = t;
                    let to = part($to, place(t)?.0, $place);
                    m.seen(t, |_| Ok(to))
                })
            };
        }
        let ways: [Way; 33] = [
            way!("VBProject", "VBComponents", "VBComponents", |_t| P::Components),
            way!("VBProject", "References", "References", |_t| P::References),
            way!("VBProject", "Collection", "VBProjects", |_t| P::Projects),
            way!("VBProject", "VBE", "VBE", |_t| P::Editor),
            way!("VBProjects", "VBE", "VBE", |_t| P::Editor),
            way!("VBProjects", "Parent", "VBE", |_t| P::Editor),
            way!("VBComponents", "Parent", "VBProject", |_t| P::Project),
            way!("VBComponents", "VBE", "VBE", |_t| P::Editor),
            way!("VBComponent", "CodeModule", "CodeModule", |t| P::Module(module_id(t)?)),
            way!("VBComponent", "Properties", "Properties", |t| P::Properties(module_id(t)?)),
            way!("VBComponent", "Collection", "VBComponents", |_t| P::Components),
            way!("VBComponent", "VBE", "VBE", |_t| P::Editor),
            way!("Properties", "Parent", "VBComponent", |t| P::Component(module_id(t)?)),
            way!("Properties", "VBE", "VBE", |_t| P::Editor),
            way!("Property", "Collection", "Properties", |t| P::Properties(module_id(t)?)),
            way!("Property", "Parent", "Properties", |t| P::Properties(module_id(t)?)),
            way!("Property", "VBE", "VBE", |_t| P::Editor),
            way!("CodeModule", "Parent", "VBComponent", |t| P::Component(module_id(t)?)),
            way!("CodeModule", "VBE", "VBE", |_t| P::Editor),
            way!("CodeModule", "CodePane", "CodePane", |t| P::Pane(module_id(t)?)),
            way!("CodePane", "CodeModule", "CodeModule", |t| P::Module(module_id(t)?)),
            way!("CodePane", "Collection", "CodePanes", |_t| P::Panes),
            way!("CodePane", "VBE", "VBE", |_t| P::Editor),
            way!("CodePane", "Window", "Window", |t| P::Window(Some(module_id(t)?))),
            way!("CodePanes", "Parent", "VBE", |_t| P::Editor),
            way!("CodePanes", "VBE", "VBE", |_t| P::Editor),
            way!("References", "Parent", "VBProject", |_t| P::Project),
            way!("References", "VBE", "VBE", |_t| P::Editor),
            way!("Reference", "Collection", "References", |_t| P::References),
            way!("Reference", "VBE", "VBE", |_t| P::Editor),
            way!("VBE", "VBProjects", "VBProjects", |_t| P::Projects),
            way!("VBE", "CodePanes", "CodePanes", |_t| P::Panes),
            way!("VBE", "MainWindow", "Window", |_t| P::Window(None)),
        ];
        for (class, member, handler) in ways {
            handlers.on(class, member, Get, handler);
        }

        handlers.on("VBE", "Version", Get, |m, t, c| {
            no_args(c)?;
            m.code(t, |_| Ok(AutoValue::text("7.01")))
        });
        handlers.on("VBE", "CommandBars", Get, |m, _, c| {
            no_args(c)?;
            m.invoke_named(&m.application(), "CommandBars", Get, &[])
        });
        handlers.on("VBProjects", "Count", Get, |m, _, c| {
            no_args(c)?;
            m.may_reach_code()?;
            Ok(AutoValue::I4(m.coded_books()?.len() as i32))
        });
        handlers.on("VBProjects", "Item", Method, |m, _, c| {
            m.may_reach_code()?;
            let books = m.coded_books()?;
            let at = match c.arg(0) {
                AutoValue::Text(name) => {
                    let name = name.to_string_lossy();
                    let mut found = None;
                    for (at, book) in books.iter().enumerate() {
                        let own = m.invoke_named(&named("VBProject", *book, P::Project), "Name", Get, &[])?;
                        if own.as_text().is_some_and(|own| own.eq_ignore_ascii_case(&name)) {
                            found = Some(at);
                            break;
                        }
                    }
                    found.ok_or_else(|| AutoError::excel(9, "Subscript out of range"))?
                }
                _ => Self::picked(c, &vec![String::new(); books.len()])?,
            };
            Ok(part("VBProject", books[at], P::Project))
        });

        for (member, read) in [
            ("Name", (|m, t, _| m.code(t, |code| Ok(AutoValue::text(&code.project.properties.name)))) as Handler<Self>),
            ("Description", |m, t, _| m.code(t, |code| Ok(AutoValue::text(&code.project.properties.description)))),
            ("HelpFile", |m, t, _| m.code(t, |code| Ok(AutoValue::text(&code.project.properties.help_file)))),
            ("HelpContextID", |m, t, _| m.code(t, |code| Ok(AutoValue::I4(code.project.properties.help_context as i32)))),
            ("Protection", |m, t, _| m.code(t, |code| Ok(AutoValue::I4(i32::from(code.locked))))),
            ("Type", |m, t, _| m.code(t, |_| Ok(AutoValue::I4(100)))),
            // The macro that asks is running, but Excel says 0 (run mode) of any project.
            ("Mode", |m, t, _| m.code(t, |_| Ok(AutoValue::I4(0)))),
            ("Saved", |m, t, _| m.code(t, |code| Ok(AutoValue::Bool(!code.units.iter().any(|unit| unit.changed))))),
            ("BuildFileName", |m, t, _| m.build_file(t)),
            ("FileName", |m, t, _| {
                m.may_reach_code()?;
                let book = object("Workbook", ObjectKey::Workbook(place(t)?.0));
                if m.invoke_named(&book, "Path", InvokeKind::Get, &[])?.as_text().is_none_or(|path| path.is_empty()) {
                    return Err(AutoError::excel(76, "Path not found"));
                }
                m.invoke_named(&book, "FullName", InvokeKind::Get, &[])
            }),
        ] {
            handlers.on("VBProject", member, Get, read);
        }
        // The members for the projects of Visual Basic itself. A workbook holds its project, so there is none to add or save alone.
        for member in ["SaveAs", "MakeCompiledFile"] {
            handlers.on("VBProject", member, Method, |m, _, _| {
                m.may_reach_code()?;
                Err(error(748))
            });
        }
        for member in ["Add", "Remove", "Open"] {
            handlers.on("VBProjects", member, Method, |m, _, _| {
                m.may_reach_code()?;
                Err(AutoError::excel(440, "Automation error"))
            });
        }
        handlers.on("VBProject", "BuildFileName", Put, |m, t, c| {
            let name = text_of(c, 0)?;
            m.code(t, |_| Ok(()))?;
            m.set_build_file(place(t)?.0, name);
            Ok(AutoValue::Empty)
        });
        handlers.on("VBProject", "Name", Put, |m, t, c| {
            let name = text_of(c, 0)?;
            m.change(t, |code| {
                if !module_text::valid_name(&name) {
                    return Err(error(50132));
                }
                if code.find(&name).is_some() {
                    return Err(error(32813));
                }
                code.project.properties.name = name;
                Ok(AutoValue::Empty)
            })
        });
        handlers.on("VBProject", "Description", Put, |m, t, c| {
            let text = text_of(c, 0)?;
            m.change(t, |code| {
                code.project.properties.description = text;
                Ok(AutoValue::Empty)
            })
        });
        handlers.on("VBProject", "HelpFile", Put, |m, t, c| {
            let text = text_of(c, 0)?;
            m.change(t, |code| {
                code.project.properties.help_file = text;
                Ok(AutoValue::Empty)
            })
        });
        handlers.on("VBProject", "HelpContextID", Put, |m, t, c| {
            let number = number_of(c, 0)?;
            m.change(t, |code| {
                code.project.properties.help_context = number as u32;
                Ok(AutoValue::Empty)
            })
        });

        handlers.on("VBComponents", "Count", Get, |m, t, c| {
            no_args(c)?;
            m.seen(t, |code| Ok(AutoValue::I4(code.units.len() as i32)))
        });
        handlers.on("VBComponents", "Item", Method, |m, t, c| {
            let id = m.seen(t, |code| {
                let names: Vec<_> = code.project.modules.iter().map(|module| module.name.clone()).collect();
                Ok(code.units[Self::picked(c, &names)?].id)
            })?;
            Ok(part("VBComponent", place(t)?.0, P::Component(id)))
        });
        // The editor opens what a macro adds.
        handlers.on("VBComponents", "Add", Method, |m, t, c| {
            let added = m.add_component(t, c)?;
            if let AutoValue::Object(own) = &added {
                m.show_code(own, m.is_form(own)?)?;
            }
            Ok(added)
        });
        handlers.on("VBComponents", "Import", Method, Self::import_component);
        handlers.on("VBComponents", "Remove", Method, Self::remove_component);
        handlers.on("VBComponents", "AddCustom", Method, |m, t, c| {
            text_of(c, 0)?;
            m.seen(t, |_| Err(AutoError::excel(440, "Automation error")))
        });

        handlers.on("VBComponent", "Name", Get, |m, t, c| {
            no_args(c)?;
            m.seen(t, |code| Ok(AutoValue::text(&code.module(module_id(t)?)?.name)))
        });
        handlers.on("CodeModule", "Name", Get, |m, t, c| {
            no_args(c)?;
            m.seen(t, |code| Ok(AutoValue::text(&code.module(module_id(t)?)?.name)))
        });
        for class in ["VBComponent", "CodeModule"] {
            handlers.on(class, "Name", Put, |m, t, c| {
                let name = text_of(c, 0)?;
                m.change(t, |code| code.rename(code.at(module_id(t)?)?, &name))?;
                Ok(AutoValue::Empty)
            });
        }
        handlers.on("VBComponent", "Type", Get, |m, t, c| {
            no_args(c)?;
            m.seen(t, |code| {
                Ok(AutoValue::I4(match code.module(module_id(t)?)?.kind {
                    ModuleKind::Standard => 1,
                    ModuleKind::Class => 2,
                    ModuleKind::Form => 3,
                    ModuleKind::Document => 100,
                }))
            })
        });
        handlers.on("VBComponent", "Saved", Get, |m, t, c| {
            no_args(c)?;
            m.seen(t, |code| Ok(AutoValue::Bool(!code.units[code.at(module_id(t)?)?].changed)))
        });
        handlers.on("VBComponent", "Designer", Get, |m, t, c| {
            no_args(c)?;
            let form = m.is_form(t)?;
            Ok(if form { super::form_design::designer_of(place(t)?.0, module_id(t)?) } else { AutoValue::Empty })
        });
        handlers.on("VBComponent", "DesignerID", Get, |m, t, c| {
            no_args(c)?;
            m.seen(t, |code| Ok(AutoValue::text(if code.module(module_id(t)?)?.kind == ModuleKind::Form { "Forms.Form" } else { "" })))
        });
        handlers.on("VBComponent", "Export", Method, Self::export_component);

        handlers.on("Properties", "Count", Get, |m, t, c| {
            no_args(c)?;
            Ok(AutoValue::I4(m.property_names(t)?.len() as i32))
        });
        handlers.on("Properties", "Item", Method, |m, t, c| {
            let mut names = m.property_names(t)?;
            // A form's say in their own way that there is none.
            let at = Self::picked(c, &names).map_err(|error| match (c.arg(0), m.is_form(t)) {
                (AutoValue::Text(_), Ok(true)) => AutoError::excel(438, "Object doesn't support this property or method"),
                _ => error,
            })?;
            Ok(part("Property", place(t)?.0, P::Property(module_id(t)?, names.swap_remove(at))))
        });
        handlers.on("Property", "Name", Get, |m, t, c| {
            no_args(c)?;
            let P::Property(_, name) = place(t)?.1 else { return Err(geometry::type_mismatch()) };
            m.seen(t, |_| Ok(AutoValue::text(name)))
        });
        handlers.on("Property", "Value", Get, |m, t, c| {
            no_args(c)?;
            m.property_value(t)
        });
        handlers.on("Property", "Value", Put, |m, t, c| m.set_property(t, c.arg(0)));
        handlers.on("Property", "Object", Get, |m, t, c| {
            no_args(c)?;
            match m.property_value(t)? {
                own @ (AutoValue::Object(_) | AutoValue::Empty) => Ok(own),
                _ => Err(geometry::type_mismatch()),
            }
        });
        handlers.on("Property", "NumIndices", Get, |m, t, c| {
            no_args(c)?;
            m.seen(t, |_| Ok(AutoValue::I2(0)))
        });

        // No property of a module takes an index.
        for kind in [Get, Put] {
            handlers.on("Property", "IndexedValue", kind, |m, t, _| {
                m.seen(t, |_| Err(bad_call()))
            });
        }
        handlers.on("Property", "Object", InvokeKind::Putref, |m, t, c| m.set_property(t, c.arg(0)));

        handlers.on("CodeModule", "CountOfLines", Get, |m, t, c| {
            no_args(c)?;
            m.code_lines(t, |lines| Ok(AutoValue::I4(lines.len() as i32)))
        });
        handlers.on("CodeModule", "CountOfDeclarationLines", Get, |m, t, c| {
            no_args(c)?;
            m.code_lines(t, |lines| Ok(AutoValue::I4(module_text::declarations(lines) as i32)))
        });
        handlers.on("CodeModule", "Lines", Get, |m, t, c| {
            let (start, count) = (number_of(c, 0)?, number_of(c, 1)?);
            m.code_lines(t, |lines| {
                let start = usize::try_from(start).ok().and_then(|line| line.checked_sub(1)).ok_or_else(bad_call)?;
                let count = usize::try_from(count).map_err(|_| bad_call())?;
                if count > 0 && start >= lines.len() {
                    return Err(bad_call());
                }
                Ok(AutoValue::text(&lines.iter().skip(start).take(count).copied().collect::<Vec<_>>().join("\r\n")))
            })
        });
        handlers.on("CodeModule", "InsertLines", Method, |m, t, c| {
            let (line, added) = (number_of(c, 0)?, entered(&text_of(c, 1)?));
            m.change_lines(t, |lines| {
                let at = usize::try_from(line).ok().and_then(|line| line.checked_sub(1)).ok_or_else(bad_call)?.min(lines.len());
                lines.splice(at..at, added);
                Ok(())
            })
        });
        handlers.on("CodeModule", "ReplaceLine", Method, |m, t, c| {
            let (line, added) = (number_of(c, 0)?, entered(&text_of(c, 1)?));
            m.change_lines(t, |lines| {
                let at = usize::try_from(line).ok().and_then(|line| line.checked_sub(1)).filter(|at| *at < lines.len()).ok_or_else(bad_call)?;
                lines.splice(at..=at, added);
                Ok(())
            })
        });
        handlers.on("CodeModule", "DeleteLines", Method, |m, t, c| {
            let (line, count) = (number_of(c, 0)?, given(c, 1).map_or(Ok(1), geometry::integer)?);
            m.change_lines(t, |lines| {
                let count = usize::try_from(count).map_err(|_| bad_call())?;
                let at = usize::try_from(line).ok().and_then(|line| line.checked_sub(1)).filter(|at| at + count <= lines.len()).ok_or_else(bad_call)?;
                lines.drain(at..at + count);
                Ok(())
            })
        });
        handlers.on("CodeModule", "AddFromString", Method, |m, t, c| m.add_code(t, &text_of(c, 0)?));
        handlers.on("CodeModule", "AddFromFile", Method, |m, t, c| {
            m.may_reach_code()?;
            let text = m.code_file(&text_of(c, 0)?)?;
            let start = if text.starts_with("VERSION ") { text.find("Attribute VB_").unwrap_or(0) } else { 0 };
            m.add_code(t, &text[start..])
        });
        handlers.on("CodeModule", "ProcStartLine", Get, |m, t, c| m.procedure(t, c, |own| AutoValue::I4(own.start as i32)));
        handlers.on("CodeModule", "ProcBodyLine", Get, |m, t, c| m.procedure(t, c, |own| AutoValue::I4(own.body as i32)));
        handlers.on("CodeModule", "ProcCountLines", Get, |m, t, c| m.procedure(t, c, |own| AutoValue::I4((own.end + 1 - own.start) as i32)));
        handlers.on("CodeModule", "ProcOfLine", Get, |m, t, c| {
            let line = number_of(c, 0)?;
            let (name, kind) = m.code_lines(t, |lines| {
                let line = usize::try_from(line).ok().filter(|line| (1..=lines.len()).contains(line)).ok_or_else(bad_call)?;
                let found = module_text::procedures(lines);
                Ok(module_text::procedure_at(&found, line).map_or((String::new(), -1), |own| (own.name.clone(), own.kind as i32)))
            })?;
            *m.runtime().app.changed_arguments.borrow_mut() = vec![(1, AutoValue::I4(kind))];
            Ok(AutoValue::text(&name))
        });
        handlers.on("CodeModule", "CreateEventProc", Method, Self::create_event);
        handlers.on("CodeModule", "Find", Method, Self::find_code);

        handlers.on("References", "Count", Get, |m, t, c| {
            no_args(c)?;
            m.seen(t, |code| Ok(AutoValue::I4(code.libraries().len() as i32)))
        });
        handlers.on("References", "Item", Method, |m, t, c| {
            let name = m.seen(t, |code| {
                if let AutoValue::Text(name) = c.arg(0) {
                    let name = name.to_string_lossy();
                    return code.libraries().into_iter().map(|own| own.name).find(|own| own.eq_ignore_ascii_case(&name)).ok_or_else(geometry::type_mismatch);
                }
                let own = usize::try_from(geometry::integer(c.arg(0))?).ok().and_then(|at| code.libraries().into_iter().nth(at.checked_sub(1)?));
                own.map(|own| own.name).ok_or_else(|| AutoError::excel(9, "Subscript out of range"))
            })?;
            Ok(part("Reference", place(t)?.0, P::Reference(name)))
        });
        handlers.on("References", "AddFromGuid", Method, |m, t, c| {
            let guid = text_of(c, 0)?;
            let (major, _) = (number_of(c, 1)?, number_of(c, 2)?);
            let own = LIBRARIES.iter().find(|(_, own, version, ..)| own.eq_ignore_ascii_case(&guid) && (major == 0 || *version as i32 >= major));
            m.add_library(t, own.ok_or_else(|| AutoError::excel(-2_147_319_779, "Object library not registered"))?)
        });
        handlers.on("References", "AddFromFile", Method, |m, t, c| {
            let path = text_of(c, 0)?;
            let file = |path: &str| path.trim_end_matches("\\3").rsplit(['\\', '/']).next().unwrap_or("").to_lowercase();
            match LIBRARIES.iter().find(|(.., own, _)| file(own) == file(&path)) {
                Some(own) => m.add_library(t, own),
                None => m.add_project(t, &m.full_path(&path)),
            }
        });
        handlers.on("References", "Remove", Method, Self::remove_library);
        for (member, read) in [
            ("Name", (|m, t, _| m.library_of(t, |own| AutoValue::text(&own.name))) as Handler<Self>),
            ("Guid", |m, t, _| m.library_of(t, |own| AutoValue::text(&own.guid))),
            ("Major", |m, t, _| m.library_of(t, |own| AutoValue::I4(own.major as i32))),
            ("Minor", |m, t, _| m.library_of(t, |own| AutoValue::I4(own.minor as i32))),
            ("FullPath", |m, t, _| m.library_of(t, |own| AutoValue::text(&own.path))),
            ("Description", |m, t, _| m.library_of(t, |own| AutoValue::text(&own.description))),
            ("BuiltIn", |m, t, _| m.library_of(t, |own| AutoValue::Bool(own.built_in))),
            ("IsBroken", |m, t, _| {
                let own = m.library_of(t, |own| own)?;
                Ok(AutoValue::Bool(m.is_missing(&own)))
            }),
            ("Type", |m, t, _| m.library_of(t, |own| AutoValue::I4(i32::from(own.guid.is_empty())))),
        ] {
            handlers.on("Reference", member, Get, read);
        }
    }
}
