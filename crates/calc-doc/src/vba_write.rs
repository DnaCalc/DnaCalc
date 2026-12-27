//! Author an Excel project from VBA source. The MS-OVBA stream layout is CalcVBA's
//! (`calcvba-ovba`); this module adds the worksheet tabs and the blank package around it.

use crate::model::{SheetName, value::ExcelText};
pub use calcvba_ovba::{SourceModule, SourceModuleKind};
use std::collections::BTreeSet;
use std::fmt;

const WORKBOOK_CODE_NAME: &str = "ThisWorkbook";
const SHEET_CODE_NAME: &str = "Sheet1";
const MAX_MODULES: usize = 1024;

/// A source project could not be authored.
#[derive(Debug, PartialEq, Eq)]
pub enum VbaWriteError {
    /// A name is invalid, reserved, duplicated, or cannot bind to the requested document.
    ModuleName(String),
    /// This module's source contains attributes, a NUL or text outside Windows-1252.
    Source(String),
    /// Invalid or duplicate tab name.
    SheetName(String),
    /// A workbook must have at least one sheet.
    NoSheets,
    /// The source project exceeds a size limit.
    Limit(&'static str),
    /// The VBA project codec could not encode the project.
    Codec(String),
    /// A stream's final chunk is shorter than 4096 bytes and does not compress below one chunk, which
    /// MS-OVBA cannot store without padding it with NULs. Add or remove a comment line in the source.
    Incompressible,
}

impl fmt::Display for VbaWriteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ModuleName(name) => {
                write!(f, "invalid, reserved or duplicate VBA module name {name:?}")
            }
            Self::Source(name) => write!(
                f,
                "invalid source in VBA module {name:?}: expected Windows-1252 code without module attributes or NUL"
            ),
            Self::SheetName(name) => write!(f, "invalid or duplicate worksheet name {name:?}"),
            Self::NoSheets => f.write_str("a macro-enabled workbook needs at least one sheet"),
            Self::Limit(limit) => write!(f, "VBA project exceeds {limit} limit"),
            Self::Codec(error) => write!(f, "cannot encode the VBA project: {error}"),
            Self::Incompressible => f.write_str(
                "a VBA stream's final chunk does not compress to fit MS-OVBA; change the source length",
            ),
        }
    }
}

impl std::error::Error for VbaWriteError {}

impl From<calcvba_ovba::WriteError> for VbaWriteError {
    fn from(error: calcvba_ovba::WriteError) -> Self {
        match error {
            calcvba_ovba::WriteError::ModuleName(name) => Self::ModuleName(name),
            calcvba_ovba::WriteError::Source(name) => Self::Source(name),
            calcvba_ovba::WriteError::Limit(limit) => Self::Limit(limit),
            other => Self::Codec(other.to_string()),
        }
    }
}

/// Write a deterministic `vbaProject.bin` with Windows-1252 source and no compiled cache.
/// This encodes module source and metadata. It does not compile or execute VBA.
pub fn write_vba_project(modules: &[SourceModule<'_>]) -> Result<Vec<u8>, VbaWriteError> {
    Ok(calcvba_ovba::write_project(modules)?)
}

/// Compress `input` as an MS-OVBA container; `None` for an incompressible final chunk shorter than
/// 4096 bytes, which the format cannot store.
pub fn compress_vba_stream(input: &[u8]) -> Option<Vec<u8>> {
    let compressed = calcvba_ovba::compress::compress(input);
    calcvba_ovba::compress::decompress(&compressed, input.len())
        .ok()
        .map(|_| compressed)
}

/// Write a blank .xlsm whose single worksheet is `Sheet1`, with the supplied VBA modules.
/// Empty document modules fill in `ThisWorkbook` and `Sheet1` when omitted.
pub fn source_vba_package(modules: &[SourceModule<'_>]) -> Result<Vec<u8>, VbaWriteError> {
    source_vba_package_for_sheets(&[SHEET_CODE_NAME], modules)
}

/// Ribbon XML parts for an authored workbook to expose through its package relationships.
#[derive(Clone, Copy, Debug, Default)]
pub struct SourceRibbon<'a> {
    /// Office 2007 customUI (namespace 2006/01).
    pub office_2007: Option<&'a [u8]>,
    /// Office 2010 customUI (namespace 2009/07).
    pub office_2010: Option<&'a [u8]>,
    /// A locally saved Quick Access Toolbar Customizations part.
    pub saved_toolbar: Option<&'a [u8]>,
}

/// Write a blank VBA workbook containing the caller's RibbonX parts.
pub fn source_vba_package_with_ribbon(
    modules: &[SourceModule<'_>],
    ribbon: SourceRibbon<'_>,
) -> Result<Vec<u8>, VbaWriteError> {
    source_vba_workbook(&[SHEET_CODE_NAME], modules, ribbon)
}

/// Write a blank .xlsm with the requested worksheet tabs in order. The VBA document code
/// names are `ThisWorkbook` and `Sheet1`, `Sheet2`, and so on, independent of the tab labels.
pub fn source_vba_package_for_sheets(
    sheet_names: &[&str],
    modules: &[SourceModule<'_>],
) -> Result<Vec<u8>, VbaWriteError> {
    source_vba_workbook(sheet_names, modules, SourceRibbon::default())
}

fn source_vba_workbook(
    sheet_names: &[&str],
    modules: &[SourceModule<'_>],
    ribbon: SourceRibbon<'_>,
) -> Result<Vec<u8>, VbaWriteError> {
    if sheet_names.is_empty() {
        return Err(VbaWriteError::NoSheets);
    }
    if sheet_names.len() >= MAX_MODULES || modules.len() > MAX_MODULES {
        return Err(VbaWriteError::Limit("module count"));
    }
    let mut tabs = BTreeSet::new();
    for name in sheet_names {
        let text = ExcelText::from_utf16_code_units(name.encode_utf16().collect());
        if SheetName::new(text).is_err()
            || name.chars().any(char::is_control)
            || !tabs.insert(name.to_lowercase())
        {
            return Err(VbaWriteError::SheetName((*name).to_owned()));
        }
    }
    let code_names: Vec<_> = (1..=sheet_names.len())
        .map(|index| format!("Sheet{index}"))
        .collect();
    let sheets: Vec<_> = sheet_names
        .iter()
        .zip(&code_names)
        .map(|(tab, code)| (*tab, Some(code.as_str())))
        .collect();
    let part = document_project(&code_names, modules)?;
    Ok(crate::blank::blank_package_with_sheets(
        &sheets,
        false,
        Some(crate::blank::Project {
            part: &part,
            workbook_code_name: Some(WORKBOOK_CODE_NAME),
            ribbon,
        }),
    ))
}

/// The `vbaProject.bin` of a workbook whose document modules are `ThisWorkbook` and `code_names`, for a package
/// that names those codes itself. Document modules that `modules` leaves out are empty.
pub fn document_project(
    code_names: &[String],
    modules: &[SourceModule<'_>],
) -> Result<Vec<u8>, VbaWriteError> {
    let documents: Vec<_> = std::iter::once((SourceModuleKind::Workbook, WORKBOOK_CODE_NAME))
        .chain(
            code_names
                .iter()
                .map(|name| (SourceModuleKind::Worksheet, name.as_str())),
        )
        .collect();

    let mut project = modules.to_vec();
    for module in modules.iter().filter(|module| {
        matches!(
            module.kind,
            SourceModuleKind::Workbook | SourceModuleKind::Worksheet
        )
    }) {
        if !documents.contains(&(module.kind, module.name)) {
            return Err(VbaWriteError::ModuleName(module.name.to_owned()));
        }
    }
    for (kind, name) in documents {
        if !modules
            .iter()
            .any(|module| module.kind == kind && module.name == name)
        {
            project.push(SourceModule {
                name,
                kind,
                source: "",
            });
        }
    }

    write_vba_project(&project)
}

impl crate::SessionVba {
    /// Author a session project, including document modules for the workbook,
    /// its formula sheet and any additional worksheets named by code name.
    pub fn from_modules(
        modules: &[SourceModule<'_>],
        additional_sheets: &[&str],
    ) -> Result<Self, VbaWriteError> {
        let codes = std::iter::once(SHEET_CODE_NAME)
            .chain(additional_sheets.iter().copied())
            .map(str::to_owned)
            .collect::<Vec<_>>();
        Ok(Self {
            project: document_project(&codes, modules)?,
            workbook_code_name: Some(WORKBOOK_CODE_NAME.into()),
            sheet_code_name: Some(SHEET_CODE_NAME.into()),
        })
    }

    /// Build a template around the held bytes. The first tab binds to the
    /// session sheet. Additional tabs supply their own document code names.
    pub fn blank_package(
        &self,
        sheet: &str,
        additional: &[(&str, Option<&str>)],
        date_1904: bool,
    ) -> Vec<u8> {
        let mut sheets = vec![(sheet, self.sheet_code_name.as_deref())];
        sheets.extend_from_slice(additional);
        crate::blank::blank_package_with_sheets(
            &sheets,
            date_1904,
            Some(crate::blank::Project {
                part: &self.project,
                workbook_code_name: self.workbook_code_name.as_deref(),
                ribbon: Default::default(),
            }),
        )
    }
}
