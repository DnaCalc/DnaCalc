//! Workbook interchange for named literal trials, over the CalcDoc authoring route.

use super::trial::{evaluate_value, invalid, local_names, scratch_context};
use crate::session::SessionOptions;
use crate::{AddinRef, Session};
use calc_doc::model::{
    ArrayFormula, ArrayKind, CellInput, CellText, FiniteNumber, FormulaForm, FormulaText,
    ModelRoot, NameScope, OpBatch, WorkbookOp,
    value::{CellKey, ExcelText, GridArea},
};
use calc_doc::{LoadedWorkbook, MemorySource, OpenPolicy, SavePolicy};
use calc_func::value::{CalcValue, CoreValue};
use calc_skin::address::column_letters;
use calc_skin::{Refusal, ScratchSheet, TestInput, Trial};
use std::{collections::BTreeSet, sync::Arc};

const SHEET: &str = "Trial";
const INPUTS: &str = "Inputs";

fn codec(error: impl std::fmt::Debug) -> Refusal {
    invalid(format!("Workbook: {error:?}"))
}

fn load(bytes: impl Into<Arc<[u8]>>) -> Result<LoadedWorkbook, Refusal> {
    let source = Arc::new(MemorySource::new(bytes));
    let opened = calc_doc::open(source, &OpenPolicy::default()).map_err(codec)?;
    calc_doc::load(&opened, &mut Default::default()).map_err(codec)
}

impl Session {
    /// Save the desktop workbench's current draft, retaining its project and bindings.
    pub fn save_workbench(
        &mut self,
        trial: Trial,
        confirm: impl FnOnce(&str) -> bool,
    ) -> Result<Vec<u8>, Refusal> {
        if self.confirm_before_save(true, confirm).map_err(invalid)? {
            return Err(invalid(
                "Workbook_BeforeSave set Cancel: the session was not saved",
            ));
        }
        export_workbook(self, trial, true)
    }

    /// Validate the draft before replacing any loaded code. Only native file dialogs
    /// supply the file's origin. Browser imports never enable or attach projects.
    pub fn open_workbench(
        &mut self,
        bytes: Vec<u8>,
        name: &str,
        origin: crate::FileOrigin,
    ) -> Result<(Trial, Vec<String>), Refusal> {
        let Imported {
            trial,
            project,
            addins,
        } = import_workbook(bytes, true)?;
        self.set_addins(addins);
        self.unload_vba_module();
        self.remove_project();
        let mut notes = Vec::new();
        if let Some((vba, input_code)) = project {
            notes = match self.open_project_with_origin(vba, name, origin) {
                Ok(report) => report.notes,
                Err(reason) => vec![reason],
            };
            self.project
                .as_mut()
                .expect("held on compile failure")
                .inputs_code_name = input_code;
        }
        Ok((trial, notes))
    }
}

pub(crate) fn export(session: &mut Session, trial: Trial) -> Result<Vec<u8>, Refusal> {
    export_workbook(session, trial, false)
}

fn export_workbook(session: &mut Session, trial: Trial, native: bool) -> Result<Vec<u8>, Refusal> {
    if trial.caller.is_some() {
        return Err(invalid(
            "Export the workbook from DNA Calc when the formula uses a caller snapshot",
        ));
    }
    let names = local_names(&trial.inputs)?;
    if let Some(scratch) = &trial.scratch {
        if !names.is_empty() {
            return Err(invalid(
                "Clear the local names before exporting a scratch worksheet",
            ));
        }
        let vba = if native {
            crate::file::session_vba(session).map_err(invalid)?
        } else {
            None
        };
        let addins = if native { session.addins() } else { &[] };
        return export_scratch(&trial, scratch, vba, addins);
    }
    let template = if native && let Some(project) = session.project() {
        project.vba.blank_package(
            SHEET,
            &[(INPUTS, project.inputs_code_name.as_deref())],
            trial.date_1904,
        )
    } else if native && session.has_vba_module() {
        let project = calc_doc::SessionVba::from_modules(&session.source_modules(), &["Sheet2"])
            .map_err(codec)?;
        project.blank_package(SHEET, &[(INPUTS, Some("Sheet2"))], trial.date_1904)
    } else {
        calc_doc::blank_package_for_sheets_in(&[SHEET, INPUTS], trial.date_1904).map_err(invalid)?
    };
    let loaded = load(template)?;
    let model = loaded.model();
    let output = model.sheets()[0].id();
    let inputs = model.sheets()[1].id();
    let mut operations = Vec::new();
    let mut column = 1u32;
    for entry in trial.inputs {
        let name = entry.name.trim();
        let Some(literal) = names.get(&calc_func::value::fold_defined_name(name)) else {
            continue;
        };
        let value = evaluate_value(
            session,
            &Trial {
                formula: literal.clone(),
                ..Trial::default()
            },
            true,
        )?
        .value;
        let array = value.as_array();
        let (rows, columns) =
            array.map_or((1, 1), |array| (array.shape().rows, array.shape().cols));
        let last = CellKey::new(inputs, rows as u32, column + columns as u32 - 1).map_err(codec)?;
        for r in 0..rows {
            for c in 0..columns {
                let item = array.and_then(|array| array.get(r, c)).unwrap_or(&value);
                operations.push(WorkbookOp::SetCell {
                    at: CellKey::new(inputs, r as u32 + 1, column + c as u32).map_err(codec)?,
                    input: excel_cell(item)?,
                });
            }
        }
        let first = CellKey::new(inputs, 1, column).map_err(codec)?;
        let reference = format!(
            "{INPUTS}!{}{}",
            absolute(first),
            if first == last {
                String::new()
            } else {
                format!(":{}", absolute(last))
            }
        );
        operations.push(WorkbookOp::SetNameFormula {
            name: name.to_owned(),
            scope: NameScope::Workbook,
            formula: Some(reference),
        });
        column = last.column() + 1;
    }
    let model = calc_doc::prepare_edit(
        model,
        &OpBatch {
            base: model.revision(),
            operations,
        },
    )
    .map_err(codec)?
    .into_model();
    let model = if native && trial.formula.trim().is_empty() {
        model
    } else {
        let at = CellKey::new(output, 1, 1).expect("worksheet origin");
        let formula = trial.formula.trim();
        let body = formula.strip_prefix('=').unwrap_or(formula);
        let entered =
            FormulaText::with_form(excel_text(body), FormulaForm::Dynamic).map_err(codec)?;
        let form = calc_doc::file_form(&entered, model.definitions().names()).map_err(codec)?;
        let spelling = ExcelText::from_utf16_code_units(form.text);
        let operation = if form.dynamic && !trial.legacy {
            let input = CellInput::Formula(
                FormulaText::with_form(spelling, FormulaForm::Dynamic).map_err(codec)?,
            );
            WorkbookOp::SetArray {
                array: ArrayFormula::new(
                    GridArea::cell(at),
                    ArrayKind::Dynamic { collapsed: false },
                ),
                input,
            }
        } else {
            let input = CellInput::Formula(
                FormulaText::with_form(spelling, FormulaForm::Legacy).map_err(codec)?,
            );
            WorkbookOp::SetCell { at, input }
        };
        calc_doc::prepare_edit(
            &model,
            &OpBatch {
                base: model.revision(),
                operations: vec![operation],
            },
        )
        .map_err(codec)?
        .into_model()
    };
    let mut snapshot = loaded.snapshot(&model);
    if native {
        let options = SessionOptions {
            locale: trial.culture,
            number_format: trial.number_format,
            date_1904: trial.date_1904,
        };
        snapshot = snapshot.with_custom_xml(vec![calc_doc::CustomXmlItem {
            namespace: crate::file::NAMESPACE.into(),
            content: crate::file::write_item(&options, session.addins()),
        }]);
    }
    let plan = calc_doc::prepare_save(&snapshot, &SavePolicy::default()).map_err(codec)?;
    let mut bytes = Vec::new();
    calc_doc::write(plan, &mut bytes).map_err(codec)?;
    Ok(bytes)
}

fn excel_text(text: &str) -> ExcelText {
    ExcelText::from_utf16_code_units(text.encode_utf16().collect())
}

fn excel_cell(value: &CalcValue) -> Result<CellInput, Refusal> {
    match value.core() {
        CoreValue::Number(value) => FiniteNumber::new(*value)
            .map(CellInput::Number)
            .ok_or_else(|| invalid("The input is not a finite number")),
        CoreValue::Logical(value) => Ok(CellInput::Logical(*value)),
        CoreValue::Text(value) => CellText::new(value.clone())
            .map(CellInput::Text)
            .ok_or_else(|| invalid("The input is longer than an Excel cell")),
        CoreValue::Error(value) => Ok(CellInput::Error(*value)),
        _ => Err(invalid(
            "Excel worksheet export requires a scalar input cell",
        )),
    }
}

fn absolute(at: CellKey) -> String {
    format!("\u{24}{}\u{24}{}", column_letters(at.column()), at.row())
}

pub(crate) fn import(bytes: Vec<u8>) -> Result<Trial, Refusal> {
    import_workbook(bytes, false).map(|file| file.trial)
}

struct Imported {
    trial: Trial,
    project: Option<(calc_doc::SessionVba, Option<String>)>,
    // Listed for a later explicit load. Opening a file never installs its add-ins.
    addins: Vec<AddinRef>,
}

fn import_workbook(bytes: Vec<u8>, native: bool) -> Result<Imported, Refusal> {
    let bytes: Arc<[u8]> = bytes.into();
    let loaded = load(Arc::clone(&bytes))?;
    if loaded.model().sheets().len() == 1 {
        if loaded
            .model()
            .definitions()
            .external_books()
            .next()
            .is_some()
        {
            return Err(invalid(
                "Open the workbook in DNA Calc to use linked workbooks",
            ));
        }
        drop(loaded);
        return import_scratch(&bytes, native);
    }
    let model = loaded.model();
    let off_scope = || {
        invalid(
            "Open this workbook in DNA Calc. Formula Explorer imports a single formula and literal named ranges exported from the workbench.",
        )
    };
    let [result, inputs] = model.sheets() else {
        return Err(off_scope());
    };
    if result.name().text().to_string_lossy() != SHEET
        || inputs.name().text().to_string_lossy() != INPUTS
        || model.definitions().external_books().next().is_some()
        || !model.definitions().tables().is_empty()
        || (!native && loaded.has_vba_project())
    {
        return Err(off_scope());
    }
    let mut formulas = model.sheet_cells(result.id()).into_iter().flatten();
    let (formula, legacy) = match (formulas.next(), formulas.next()) {
        (Some((_, CellInput::Formula(formula))), None) => (
            format!("={}", formula.rendered().to_string_lossy()),
            formula.form() == FormulaForm::Legacy,
        ),
        (None, None) if native => (String::new(), false),
        _ => return Err(off_scope()),
    };
    let mut seen = BTreeSet::new();
    let mut entries = Vec::new();
    for name in model.definitions().names() {
        if name.scope != NameScope::Workbook
            || name.hidden
            || name.function
            || name.vb_procedure
            || name.xlm
        {
            return Err(off_scope());
        }
        let area = named_range(inputs.id(), &name.formula).ok_or_else(off_scope)?;
        let mut rows = Vec::new();
        for row in area.first().row()..=area.last().row() {
            let mut cols = Vec::new();
            for col in area.first().column()..=area.last().column() {
                let key = CellKey::new(inputs.id(), row, col).expect("cell in checked input range");
                if !seen.insert(key) {
                    return Err(off_scope());
                }
                let value = excel_literal(model, key).ok_or_else(off_scope)?;
                cols.push(value);
            }
            rows.push(cols.join(","));
        }
        let constant = if area.cell_count() == 1 {
            rows.remove(0)
        } else {
            format!("{{{}}}", rows.join(";"))
        };
        entries.push(TestInput {
            name: name.name.clone(),
            constant,
        });
    }
    if seen.len() != model.sheet_cells(inputs.id()).into_iter().flatten().count() {
        return Err(off_scope());
    }
    local_names(&entries)?;
    let project = if let Some(part) = loaded.vba_project(&Default::default()).map_err(codec)? {
        let names = loaded.vba_document_names().map_err(codec)?;
        let code = |sheet| {
            names
                .iter()
                .find(|(_, id)| *id == sheet)
                .map(|(name, _)| name.clone())
        };
        Some((
            calc_doc::SessionVba {
                project: part.bytes,
                workbook_code_name: code(None),
                sheet_code_name: code(Some(result.id())),
            },
            code(Some(inputs.id())),
        ))
    } else {
        None
    };
    let (options, addins) = if native {
        loaded
            .custom_xml(crate::file::NAMESPACE)
            .map_err(codec)?
            .into_iter()
            .next()
            .map(|(_, xml)| crate::file::read_item(&xml).map_err(invalid))
            .transpose()?
            .unwrap_or_default()
    } else {
        Default::default()
    };
    Ok(Imported {
        trial: Trial {
            formula,
            culture: options.locale,
            number_format: options.number_format,
            now: None,
            inputs: entries,
            caller: None,
            scratch: None,
            date_1904: loaded.date_system() == calc_doc::DateSystem::Date1904,
            legacy,
        },
        project,
        addins,
    })
}

fn import_scratch(bytes: &[u8], native: bool) -> Result<Imported, Refusal> {
    let (session, vba) = crate::file::open(bytes).map_err(|error| invalid(error.to_string()))?;
    let authored = crate::shown::authored_of(&session);
    if (!native && (vba.is_some() || !session.addins().is_empty()))
        || !authored.style.is_default()
        || !authored.cf_rules.is_empty()
    {
        return Err(Refusal::NotModelled {
            what: "Scratch worksheet files with VBA, add-ins or saved result styles".into(),
            owner: "dc-iopjy".into(),
        });
    }
    let (sheet, _) = session.sheets().next().expect("opened scratch worksheet");
    Ok(Imported {
        trial: Trial {
            formula: authored.formula,
            culture: authored.locale,
            number_format: authored.number_format,
            date_1904: authored.date_1904,
            legacy: authored.legacy,
            scratch: Some(ScratchSheet {
                sheet: sheet.into(),
                formula_cell: authored.formula_cell,
                cells: authored.grid,
            }),
            ..Trial::default()
        },
        project: vba.map(|project| (project, None)),
        addins: session.addins().to_vec(),
    })
}

fn export_scratch(
    trial: &Trial,
    scratch: &ScratchSheet,
    vba: Option<calc_doc::SessionVba>,
    addins: &[AddinRef],
) -> Result<Vec<u8>, Refusal> {
    let (fixture, at) = scratch_context(scratch)?;
    let mut session = Session::new(&scratch.sheet).map_err(codec)?;
    session.set_addins(addins.to_vec());
    session.set_formula(&trial.formula);
    session.set_options(SessionOptions {
        locale: trial.culture.clone(),
        number_format: trial.number_format.clone(),
        date_1904: trial.date_1904,
    });
    let form = if trial.legacy {
        calc_fml::FormulaForm::Legacy
    } else {
        calc_fml::FormulaForm::Dynamic
    };
    let environment = crate::environment(&trial.culture, trial.now, trial.date_1904);
    session
        .with_trial(fixture, at, environment, form, |session| {
            crate::file::save_session(session, false, vba)
        })
        .map_err(invalid)
}

fn named_range(sheet: calc_func::value::SheetId, formula: &str) -> Option<GridArea> {
    let (name, addresses) = formula.trim_start_matches('=').split_once('!')?;
    if name.trim_matches('\'') != INPUTS {
        return None;
    }
    let to_key = |address: &str| {
        let (row, col) = calc_skin::address::parse_address(address)?;
        CellKey::new(sheet, row, col).ok()
    };
    let (first, last) = addresses.split_once(':').unwrap_or((addresses, addresses));
    GridArea::new(to_key(first)?, to_key(last)?).ok()
}

fn excel_literal(model: &ModelRoot, key: CellKey) -> Option<String> {
    let value = match model.cell(key)? {
        CellInput::Number(value) => CalcValue::number(value.get()),
        CellInput::Logical(value) => CalcValue::logical(*value),
        CellInput::Text(value) => CalcValue::text(value.text().clone()),
        CellInput::Error(value) => CalcValue::error(*value),
        CellInput::Formula(_) => return None,
    };
    calc_formula_kernel::display::formula_literal(&value).ok()
}
