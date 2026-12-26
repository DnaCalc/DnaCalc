//! What a workbook says of its own functions, and the one list of the functions that a person can call in it beside the
//! built-in ones. The places are those that ExcelDna.IntelliSense reads (docs/architecture/ADDIN_INTELLISENSE.md).

use std::collections::BTreeSet;

use calc_doc_model::NameScope;
use calc_doc_model::value::{CellKey, SheetId};
use calc_fml::{CallableDescriptor, CallableDocs, CallableParameter};
use calc_value::fold_workbook_name;
use calc_xll_values::{FUNCTION_INFO_NAMESPACE, function_info, function_info_rows};

use crate::{HostState, ProjectionRequest, lambda_parameters, project};

/// The worksheet that holds descriptions.
const SHEET: &str = "_IntelliSense_";
/// The most cells of that worksheet that are read: four thousand functions of eight arguments.
const MOST_CELLS: u32 = 80_000;

impl HostState {
    /// What the workbook's custom XML and its `_IntelliSense_` worksheet say of functions. The worksheet comes last, so
    /// it wins.
    pub fn function_docs(&self) -> Vec<CallableDocs> {
        let mut docs = Vec::new();
        for part in self.custom_xml_parts().unwrap_or_default() {
            let named = part.schemas.iter().any(|schema| schema == FUNCTION_INFO_NAMESPACE)
                || part.content.windows(FUNCTION_INFO_NAMESPACE.len()).any(|text| text == FUNCTION_INFO_NAMESPACE.as_bytes());
            if named {
                docs.extend(function_info(&part.content).unwrap_or_default());
            }
        }
        if let Some(sheet) = self.sheets().iter().find(|sheet| sheet.name().text().to_string_lossy().eq_ignore_ascii_case(SHEET)) {
            docs.extend(function_info_rows(&self.texts(sheet.id())));
        }
        docs
    }

    /// The texts of a worksheet's used cells, row by row. A cell of another kind counts as empty.
    fn texts(&self, sheet: SheetId) -> Vec<Vec<String>> {
        let Some(area) = self.used_area(sheet) else { return Vec::new() };
        let columns = area.column_count();
        let rows = area.row_count().min(MOST_CELLS / columns.max(1));
        let cells = (0..rows).flat_map(|row| (0..columns).map(move |column| (row, column)))
            .filter_map(|(row, column)| CellKey::new(sheet, area.first().row() + row, area.first().column() + column).ok())
            .collect();
        let Ok(page) = project(self, &ProjectionRequest { cells }) else { return Vec::new() };
        page.cells().chunks(columns as usize)
            .map(|row| {
                row.iter()
                    .map(|cell| cell.value().shown().and_then(|value| value.as_text().map(|text| text.to_string_lossy())).unwrap_or_default())
                    .collect()
            })
            .collect()
    }

    /// Every function that a formula of this workbook can call by its name and that is not built in: those of add-ins and
    /// of VBA code, and the names whose formula is a LAMBDA. In name order. `beside` is what the `.intellisense.xml` file
    /// beside the workbook says, where the program can read one.
    pub fn callable_functions(&self, beside: &[CallableDocs]) -> Vec<CallableDescriptor> {
        let mut table = self.functions.clone();
        table.document(beside);
        table.document(&self.macro_options_docs());
        table.document(&self.function_docs());
        let own = |name: &str| table.contains(name);
        let mut found: Vec<CallableDescriptor> = table.names()
            // `Module1.Area` is `Area` again, unless two modules have an `Area`.
            .filter(|name| {
                let short = name.split_once('.').map(|(_, short)| short);
                let vba = |name: &str| table.descriptor(None, name).filter(|held| held.origin.starts_with("VBA "));
                !short.is_some_and(|short| own(short) && vba(short).zip(vba(name)).is_some_and(|(a, b)| a.origin == b.origin))
            })
            .map(|name| match table.descriptor(None, name) {
                Some(descriptor) => descriptor.clone(),
                None => CallableDescriptor { name: name.to_owned(), ..CallableDescriptor::default() },
            })
            .collect();
        let taken: BTreeSet<String> = found.iter().map(|function| fold_workbook_name(&function.name)).collect();
        for name in self.defined_names() {
            if name.hidden || name.scope != NameScope::Workbook || taken.contains(&fold_workbook_name(&name.name)) {
                continue;
            }
            // Most names are places, and a large workbook has thousands.
            if !name.formula.as_bytes().windows(6).any(|text| text.eq_ignore_ascii_case(b"LAMBDA")) {
                continue;
            }
            let Some(parameters) = lambda_parameters(&format!("={}", name.formula.trim_start_matches('='))) else { continue };
            found.push(CallableDescriptor {
                name: name.name.clone(),
                origin: "LAMBDA".into(),
                description: name.comment.clone().unwrap_or_default(),
                parameters: parameters.iter().map(|text| CallableParameter::named(text, "")).collect(),
                ..CallableDescriptor::default()
            });
        }
        found.sort_by_cached_key(|function| fold_workbook_name(&function.name));
        found
    }

    /// What `Application.MacroOptions` said of the workbook's own functions: the description is the comment of a hidden
    /// name, and the arguments' help stands by itself.
    fn macro_options_docs(&self) -> Vec<CallableDocs> {
        let bare = |name: &str| name.rsplit(['!', '.']).next().unwrap_or(name).to_owned();
        let described = self.defined_names().into_iter()
            .filter(|name| name.function || name.vb_procedure)
            .filter_map(|name| Some(CallableDocs { name: bare(&name.name), description: name.comment.clone()?, ..CallableDocs::default() }));
        let arguments = self.model.definitions().vba_argument_help_edits().iter().map(|(name, texts)| CallableDocs {
            name: bare(name),
            parameters: texts.iter().map(|text| CallableParameter::named("", text.to_string_lossy())).collect(),
            ..CallableDocs::default()
        });
        described.chain(arguments).collect()
    }
}
