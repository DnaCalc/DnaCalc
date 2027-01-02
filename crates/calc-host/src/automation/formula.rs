//! Range formula and text properties. Formula writes select the Excel dialect and
//! share the session's typed-entry path, range relocation and recalculation.
use super::*;
use crate::{CellInput, ProgramEntry, SessionCommand};
use calc_doc_model::{ArrayKind, FormulaForm};

const FORMULA_OWNER: &str = "dc-17spk.12";

/// Why a Range.Formula answer is the simplest Excel-like one: ~/codex-runs/eng4/excel-questions.md.
impl WorkbookAutomation {
    pub(super) fn register_formula(handlers: &mut Handlers<Self>) {
        handlers.on("Application", "ConvertFormula", InvokeKind::Method, Self::app_convert_formula);
        handlers.on("Range", "Formula", InvokeKind::Get, Self::range_formula);
        handlers.on("Range", "Formula", InvokeKind::Put, Self::put_formula);
        for name in ["Formula2", "Formula2Local"] {
            handlers.on("Range", name, InvokeKind::Get, Self::range_formula);
            handlers.on("Range", name, InvokeKind::Put, Self::put_formula2);
        }
        // Local formulas are the same text where the language and separators are Excel's own, and refused elsewhere.
        handlers.on("Range", "FormulaLocal", InvokeKind::Get, Self::range_formula);
        handlers.on("Range", "FormulaLocal", InvokeKind::Put, Self::put_formula);
        for name in ["FormulaR1C1Local", "Formula2R1C1", "Formula2R1C1Local"] {
            handlers.on("Range", name, InvokeKind::Get, Self::range_formula_r1c1);
        }
        handlers.on("Range", "FormulaR1C1Local", InvokeKind::Put, Self::put_formula_r1c1);
        for name in ["Formula2R1C1", "Formula2R1C1Local"] {
            handlers.on("Range", name, InvokeKind::Put, |m, t, c| m.formula_put(t, c, true, FormulaForm::Dynamic));
        }
        handlers.on(
            "Range",
            "FormulaArray",
            InvokeKind::Get,
            Self::range_formula_array,
        );
        handlers.on(
            "Range",
            "FormulaArray",
            InvokeKind::Put,
            Self::put_formula_array,
        );
        handlers.on(
            "Range",
            "FormulaR1C1",
            InvokeKind::Get,
            Self::range_formula_r1c1,
        );
        handlers.on(
            "Range",
            "FormulaR1C1",
            InvokeKind::Put,
            Self::put_formula_r1c1,
        );
        handlers.on("Range", "Text", InvokeKind::Get, Self::cells_text);
    }

    /// The projected cells of the first area, row-major (session reads only).
    fn session_cells(
        access: &mut Access<'_>,
        area: GridArea,
        what: &str,
    ) -> Result<Vec<crate::ProjectedCell>, AutoError> {
        let Access::Session(session, _) = access else {
            return Err(AutoError::not_modelled(
                format!("{what} inside a worksheet invocation"),
                OWNER,
            ));
        };
        if area.cell_count() > 1_048_576 {
            return Err(AutoError::not_modelled(
                format!("{what} materialization limit"),
                OWNER,
            ));
        }
        let mut cells = Vec::with_capacity(area.cell_count() as usize);
        for row in area.first().row()..=area.last().row() {
            for col in area.first().column()..=area.last().column() {
                cells.push(CellKey::new(area.sheet(), row, col).expect("cell in valid area"));
            }
        }
        crate::project(session.host(), &ProjectionRequest { cells })
            .map(|page| page.cells().to_vec())
            .map_err(|e| AutoError::not_modelled(e.to_string(), OWNER))
    }

    fn shaped(area: GridArea, mut values: Vec<AutoValue>) -> Reply {
        if values.len() == 1 {
            return Ok(values.remove(0));
        }
        Ok(AutoValue::Array(Box::new(AutoArray::matrix(
            area.row_count(),
            area.column_count(),
            (1, 1),
            values,
        ))))
    }

    fn app_convert_formula(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        use calc_fml::reference::{ReferenceNotation, ReferenceType};

        let invalid = || AutoError::excel(1004, "Application-defined or object-defined error");
        if call.args.len() > 5 {
            return Err(geometry::bad_count());
        }
        let relative_to = match call.arg(4) {
            AutoValue::Missing | AutoValue::Empty => None,
            AutoValue::Object(ObjectRef {
                key: ObjectKey::Range(reference) | ObjectKey::RangeView { reference, .. },
                ..
            }) => Some(reference),
            _ => return Err(geometry::type_mismatch()),
        };
        let routed = match relative_to {
            Some(reference) => self.range_book_call(reference, target, call),
            None => self.active_book_call(target, call),
        };
        if let Some(reply) = routed {
            return reply;
        }
        let style = |value| match geometry::integer(value)? {
            1 => Ok(ReferenceNotation::A1),
            -4150 => Ok(ReferenceNotation::R1C1),
            _ => Err(invalid()),
        };
        let input = call.arg(0).as_text().ok_or_else(geometry::type_mismatch)?;
        if input.encode_utf16().count() > 255 {
            return Err(invalid());
        }
        let body = input.strip_prefix('=').ok_or_else(invalid)?;
        let from = style(call.arg(1))?;
        let to = match call.arg(2) {
            AutoValue::Missing | AutoValue::Empty => from,
            arg => style(arg)?,
        };
        let reference_type = match call.arg(3) {
            AutoValue::Missing | AutoValue::Empty => None,
            arg => Some(match geometry::integer(arg)? {
                1 => ReferenceType::Absolute,
                2 => ReferenceType::AbsoluteRow,
                3 => ReferenceType::AbsoluteColumn,
                4 => ReferenceType::Relative,
                _ => return Err(invalid()),
            }),
        };
        self.with_target(target, |access, meta| {
            let at = if let Some(reference) = relative_to {
                let range = self.resolve(access, reference)?;
                let [area] = range.areas() else {
                    return Err(invalid());
                };
                if area.first() != area.last() {
                    return Err(invalid());
                }
                area.first()
            } else {
                match access {
                    Access::Invocation(context) => context.user_view().map(|view| view.selection),
                    Access::Session(..) => self.book_active(meta),
                }
                .ok_or_else(invalid)?
            };
            let formula = calc_engine::convert_formula_reference_type(
                &meta.model, body, at, from, to, reference_type,
            )
            .ok_or_else(invalid)?;
            Ok(AutoValue::text(&format!("={formula}")))
        })
    }

    /// What Excel's `Range.Formula` answers (dc-piw0.10 Q16): always a String. A formula is its text in
    /// canonical case with the spaces around `:` removed (`=SUM( A1:A2 )`); a constant is its text: a number
    /// to 15 significant digits (a date-formatted number is its serial), TRUE/FALSE, an error constant
    /// `#N/A`, text as it is (a quote prefix is dropped), an empty cell `""`. A range answers a 2-D array.
    fn range_formula(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.formula_get(target, call, false)
    }
    /// `Range.FormulaR1C1`: the same answer with every reference of a formula spelled relative to its own
    /// cell (`=RC[-1]*2`); constants are as `Range.Formula` gives them.
    fn range_formula_r1c1(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.formula_get(target, call, true)
    }
    fn formula_get(&self, target: &ObjectRef, call: &Call<'_>, r1c1: bool) -> Reply {
        self.with_range(target, |access, meta, range, _| {
            no_args(call)?;
            let area = range.areas()[0];
            if let Access::Invocation(context) = access
                && let Some(own) = own_formula(&mut **context, area, call, r1c1)
            {
                return Ok(own);
            }
            if let Access::Invocation(context) = access
                && !call.member.name.ends_with("Local")
                && area.cell_count() <= 1_048_576
            {
                let formula2 = call.member.name.starts_with("Formula2");
                let values = calc_func::area_cells(area).map(|at| formula_while_calculating(&mut **context, &meta.model, at, r1c1, formula2));
                return Self::shaped(area, values.collect::<Result<_, _>>()?);
            }
            let cells = Self::session_cells(access, area, "Range.Formula")?;
            let local = call.member.name.ends_with("Local");
            let region = match access {
                Access::Session(session, _) if local => session.host().entry_environment().profile,
                _ => None,
            };
            let formula2 = call.member.name.starts_with("Formula2");
            // The one local member whose answers for spilled cells and data tables were measured.
            let local = call.member.name == "Formula2Local";
            let own = match access {
                Access::Session(session, _) => own_function_names(session.host()),
                Access::Invocation(_) => Vec::new(),
            };
            let root = access_model(access);
            let values = cells
                .iter()
                .map(|cell| {
                    let mut at = cell.at();
                    let mut input = cell.input();
                    // P09: every fixed-array member reads the formula at the array's anchor.
                    if let Some(root) = root
                        && let Some(array) = root.array_containing(at)
                        && array.kind() == ArrayKind::Legacy
                    {
                        at = array.anchor();
                        input = root.cell(at);
                    }
                    // What a data table fills reads `=TABLE(,A1)` (its Formula2: Excel 16.0.20625, engine case data-table).
                    if input.is_none() && !r1c1 && !local
                        && let Some(root) = root
                        && root.definitions().data_table_containing(at).is_some()
                    {
                        return Ok(AutoValue::text(&crate::shown_formula(root, at).unwrap_or_default()));
                    }
                    // What a PivotTable shows reads as if it were typed (Excel 16.0.20625, dc-2y7n7.1).
                    if input.is_none() && let (Some(root), ProjectedValue::Calculated { value, .. }) = (root, cell.value())
                        && root.definitions().pivots().contains(at)
                    {
                        return match value.core_ref() {
                            calc_value::CoreRef::Number(number) => {
                                let number = calc_doc_model::FiniteNumber::new(number).map(CellInput::Number);
                                Ok(AutoValue::text(&constant_entry_text(number.as_ref())))
                            }
                            calc_value::CoreRef::Text(text) => Ok(AutoValue::Text(text.clone())),
                            calc_value::CoreRef::Empty => Ok(AutoValue::text("")),
                            calc_value::CoreRef::Error(error) => Ok(AutoValue::text(&constant_entry_text(Some(&CellInput::Error(error))))),
                            calc_value::CoreRef::Logical(truth) => Ok(AutoValue::text(&constant_entry_text(Some(&CellInput::Logical(truth))))),
                            _ => Err(AutoError::not_modelled("Range.Formula of this value of a PivotTable", FORMULA_OWNER)),
                        };
                    }
                    let Some(CellInput::Formula(formula)) = input else {
                        return if formula2 && !local {
                            match (cell.spill(), cell.value()) {
                                (Some(crate::ProjectedSpill::Filled(_)), _)
                                | (_, ProjectedValue::Empty) => Ok(AutoValue::text("")),
                                // A constant reads as text here too (Excel 16.0.20729).
                                (_, ProjectedValue::Literal(_)) => Ok(match input {
                                    Some(CellInput::Text(text)) => AutoValue::Text(text.text().clone()),
                                    input => AutoValue::text(&constant_entry_text(input)),
                                }),
                                _ => Err(AutoError::not_modelled(
                                    "Range.Formula2 of a spill cell",
                                    FORMULA_OWNER,
                                )),
                            }
                        } else if let Some(CellInput::Text(text)) = input {
                            // The stored code units, an unpaired surrogate too (ww17 E11).
                            Ok(AutoValue::Text(text.text().clone()))
                        } else {
                            Ok(AutoValue::text(&constant_entry_text(input)))
                        };
                    };
                    let text = formula_entry_text(input, &own);
                    let shown = if formula2 {
                        let shown = formula2_source(&text, formula.form(), root, at)?;
                        match root {
                            Some(root) if r1c1 => convert_text(root, &shown, at, false)?,
                            _ => shown,
                        }
                    } else {
                        let shown = legacy_source(&text, formula.form(), root, at);
                        match root {
                            Some(root) if r1c1 => convert_text(root, &shown, at, false)?,
                            _ => shown,
                        }
                    };
                    let shown = match root {
                        Some(root) => calc_engine::shown_books(root, shown, true),
                        None => shown,
                    };
                    Ok(AutoValue::text(&local_text::shown(region, shown)))
                })
                .collect::<Result<Vec<_>, AutoError>>()?;
            Self::shaped(area, values)
        })
    }

    /// Excel 20625's ww36 COM readings: a fixed-array member reads the whole array's
    /// formula. A dynamic spill child reads its anchor here and an empty string in Formula2.
    fn range_formula_array(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.with_range(target, |access, _, range, _| {
            no_args(call)?;
            let unsupported = || AutoError::not_modelled(call.label(), FORMULA_OWNER);
            let [area] = range.areas() else {
                return Err(unsupported());
            };
            let Access::Session(session, _) = access else {
                return Err(unsupported());
            };
            let host = session.host();
            let root = host.model();
            let own = own_function_names(host);
            let first = area.first();
            if let Some(array) = root.array_containing(first)
                && array.kind() == ArrayKind::Legacy
                && array.area().contains(area.last())
            {
                return match root.cell(array.anchor()) {
                    input @ Some(CellInput::Formula(_)) => {
                        let formula = formula_entry_text(input, &own);
                        Ok(AutoValue::text(&host.shown_formula_text(array.anchor(), &formula)))
                    }
                    _ => Err(unsupported()),
                };
            }
            if area.cell_count() != 1 {
                return Err(unsupported());
            }
            let page = crate::project(host, &ProjectionRequest { cells: vec![first] })
                .map_err(|e| AutoError::not_modelled(e.to_string(), FORMULA_OWNER))?;
            let cell = &page.cells()[0];
            let at = match cell.spill() {
                Some(crate::ProjectedSpill::Filled(spill)) => spill.first(),
                _ => first,
            };
            let input = if at == first {
                cell.input()
            } else {
                root.cell(at)
            };
            match input {
                Some(CellInput::Formula(formula)) => {
                    let text = formula_entry_text(input, &own);
                    Ok(AutoValue::text(&formula2_source(
                        &text,
                        formula.form(),
                        Some(root),
                        at,
                    )?))
                }
                Some(CellInput::Text(text)) => Ok(AutoValue::Text(text.text().clone())),
                None if matches!(cell.value(), ProjectedValue::Empty) => Ok(AutoValue::text("")),
                _ => Err(unsupported()),
            }
        })
    }

    /// The text the cells show under their number formats, the way the grid draws it, fitted to the
    /// column width (dc-piw0.10 Q16): General shrinks the decimals (`0.33333333` in 10 characters,
    /// `0.3` in 3), a number that cannot fit shows as many `#` as fit. A range answers the text its cells
    /// share, Null when they differ.
    fn cells_text(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.with_range(target, |access, _, range, _| {
            no_args(call)?;
            let area = range.areas()[0];
            if let Access::Invocation(context) = access
                && area.cell_count() <= 1_048_576
            {
                return texts_while_calculating(&mut **context, area);
            }
            let cells = Self::session_cells(access, area, "Range.Text")?;
            let Access::Session(session, strict) = access else {
                unreachable!("session_cells refused");
            };
            let host = session.host();
            let mut shared: Option<String> = None;
            let ruled = host.ruled_number_formats(area);
            let width = area.column_count() as usize;
            for (i, cell) in cells.iter().enumerate() {
                if *strict && let Some(provenance) = observed_provenance(cell.value()) {
                    super::observe_macro_value(
                        session,
                        crate::MacroObservation { at: cell.at(), provenance },
                        area.cell_count() == 1,
                    );
                }
                let at = CellKey::new(
                    area.sheet(),
                    area.first().row() + (i / width) as u32,
                    area.first().column() + (i % width) as u32,
                )
                .expect("cell in valid area");
                let look = ruled.as_ref().and_then(|ruled| ruled.look(host, at));
                let text = match look.and_then(|look| look.number_format) {
                    // The number format of a conditional format shows (Excel 16.0.20729).
                    Some(code) if !host.checkbox(at) => {
                        Self::text_in_format(host, cell, Some(&code), Some(host.column_characters(at.sheet(), at.column())))?
                    }
                    _ => Self::text_of_cell(host, cell, at)?,
                };
                match &shared {
                    None => shared = Some(text),
                    Some(first) if *first == text => {}
                    Some(_) => return Ok(AutoValue::Null),
                }
            }
            Ok(AutoValue::text(&shared.unwrap_or_default()))
        })
    }

    pub(super) fn text_of_cell(
        host: &crate::HostState,
        cell: &crate::ProjectedCell,
        at: CellKey,
    ) -> Result<String, AutoError> {
        // A checkbox shows no text (Excel 16.0.20729).
        if host.checkbox(at) && cell.value().shown().is_some_and(|value| value.as_logical().is_some()) {
            return Ok(String::new());
        }
        let width = host.column_characters(at.sheet(), at.column());
        Self::text_in_width(host, cell, at, Some(width))
    }

    /// The text a cell shows in a column of `width` characters, or in one wide enough for it.
    pub(crate) fn text_in_width(
        host: &crate::HostState,
        cell: &crate::ProjectedCell,
        at: CellKey,
        width: Option<f64>,
    ) -> Result<String, AutoError> {
        Self::text_in_format(host, cell, host.number_format(at), width)
    }

    /// The same in the number format `code`.
    fn text_in_format(
        host: &crate::HostState,
        cell: &crate::ProjectedCell,
        code: Option<&str>,
        width: Option<f64>,
    ) -> Result<String, AutoError> {
        let value = match cell.value() {
            ProjectedValue::Empty => return Ok(String::new()),
            ProjectedValue::Literal(v) | ProjectedValue::Calculated { value: v, .. } => v.clone(),
            ProjectedValue::FileCached(cache) => cache.value().to_value(),
            ProjectedValue::Stale(stale) if stale.cause() == crate::StaleCause::InterruptedAsync => {
                return Ok(WorksheetErrorCode::Calc.excel_spelling().to_owned());
            }
            ProjectedValue::Stale(stale) => stale.displayed_value().unwrap_or_else(CalcValue::empty),
            ProjectedValue::NotModeled { .. } => {
                return Err(AutoError::not_modelled(
                    "Range.Text of an unmodelled formula",
                    OWNER,
                ));
            }
        };
        Self::value_in_format(host, &value, code, width)
    }

    /// The text the cell `at` would show for `value`, by its number format.
    pub(crate) fn value_in_width(
        host: &crate::HostState,
        value: &CalcValue,
        at: CellKey,
        width: Option<f64>,
    ) -> Result<String, AutoError> {
        Self::value_in_format(host, value, host.number_format(at), width)
    }

    /// The same in the number format `code`.
    pub(crate) fn value_in_format(
        host: &crate::HostState,
        value: &CalcValue,
        code: Option<&str>,
        width: Option<f64>,
    ) -> Result<String, AutoError> {
        let fits = width.map(|width| width.floor().max(0.0) as usize);
        let environment = host.entry_environment();
        // A session without a regional profile shows numbers as en-US does.
        let fallback;
        let profile = match environment.profile.as_ref() {
            Some(profile) => profile,
            None => {
                fallback = calc_func::locale::format_profile(calc_func::locale::LocaleId::EnUs);
                &fallback
            }
        };
        let general = |value: &CalcValue| -> Result<String, AutoError> {
            Ok(match value.core_ref() {
                CoreRef::Number(n) => {
                    let text = calc_func::general_format(profile, n);
                    match fits {
                        Some(fits) => fit_general(profile.decimal_separator, n, text, fits),
                        None => text,
                    }
                }
                CoreRef::Text(t) => t.to_string_lossy(),
                CoreRef::Logical(true) => "TRUE".to_owned(),
                CoreRef::Logical(false) => "FALSE".to_owned(),
                CoreRef::Error(_) => return Self::error_text(&value),
                CoreRef::Empty => String::new(),
                _ => return Err(AutoError::not_modelled("Range.Text cell kind", OWNER)),
            })
        };
        Ok(match code {
            Some(code)
                if !code.eq_ignore_ascii_case("general")
                    && matches!(value.core_ref(), CoreRef::Number(_) | CoreRef::Text(_)) =>
            {
                let system = if host.declared_date1904() {
                    calc_func::locale::DateSystem::System1904
                } else {
                    calc_func::locale::DateSystem::System1900
                };
                match calc_func::cell_text(profile, system, &value, code) {
                    // A number that does not fit shows as many `#` as the column has characters.
                    Ok(text) => match fits {
                        Some(fits) if matches!(value.core_ref(), CoreRef::Number(_)) && text.chars().count() > fits
                            && !narrower(&text, width.unwrap_or_default()) =>
                        {
                            "#".repeat(fits.max(1))
                        }
                        _ => text,
                    },
                    Err(calc_func::CellFormatError::Unshowable) if fits.is_some() => "#".repeat(fits.unwrap_or(1).max(1)),
                    Err(_) => general(&value)?,
                }
            }
            _ => general(&value)?,
        })
    }

    fn error_text(value: &CalcValue) -> Result<String, AutoError> {
        value
            .as_error()
            .map(|code| code.excel_spelling().to_owned())
            .ok_or_else(|| AutoError::not_modelled("Range.Text error", OWNER))
    }

    /// An argument as the text a user would type: text as it is, numbers by their shortest
    /// round-trip decimal, logicals as TRUE/FALSE, Empty and Null as nothing (a clear).
    pub(super) fn entry_of(value: &AutoValue) -> Result<String, AutoError> {
        Ok(match value {
            AutoValue::Empty | AutoValue::Missing | AutoValue::Null => String::new(),
            AutoValue::Text(t) => t.to_string_lossy(),
            AutoValue::R8(n) => n.to_string(),
            AutoValue::I4(n) => n.to_string(),
            AutoValue::I2(n) => n.to_string(),
            AutoValue::R4(n) => n.to_string(),
            AutoValue::Currency(n) => (*n as f64 / 10_000.0).to_string(),
            AutoValue::Bool(true) => "TRUE".to_owned(),
            AutoValue::Bool(false) => "FALSE".to_owned(),
            _ => {
                return Err(AutoError::not_modelled(
                    "Range.Formula put of this value type",
                    OWNER,
                ));
            }
        })
    }

    fn put_formula(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if matches!(call.args.as_slice(), [AutoValue::Date(_)]) {
            return self.mutate_range(target, call, |session, range| {
                self.write_range(session, range, call.args.last(), super::mutation::RangeValueMode::Value)
            });
        }
        self.formula_put(target, call, false, FormulaForm::Legacy)
    }
    fn put_formula2(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.formula_put(target, call, false, FormulaForm::Dynamic)
    }
    /// P09: one text formula over the selected rectangle becomes one fixed CSE array.
    fn put_formula_array(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.mutate_range_with_owner(target, call, FORMULA_OWNER, |session, range| {
            if call.args.len() != 1 {
                return Err(geometry::bad_count());
            }
            let unsupported =
                || AutoError::not_modelled("Range.FormulaArray formula argument", FORMULA_OWNER);
            let AutoValue::Text(source) = call.arg(0) else {
                return Err(unsupported());
            };
            let units = source.utf16_code_units();
            if units.len() > 255 {
                return Err(unsupported());
            }
            let source = String::from_utf16(units).map_err(|_| unsupported())?;
            let edit = session
                .prepare_legacy_array_by_program(range.areas()[0], &source)
                .map_err(|error| {
                    AutoError::not_modelled(format!("{}: {error}", call.label()), FORMULA_OWNER)
                })?;
            // An entry: calculated at once under manual calculation too.
            Ok(SessionCommand::EnterValues { edits: vec![edit], entered: range.areas()[0] })
        })
    }
    /// `Range.FormulaR1C1` put: a formula's references are read relative to the cell they are entered in
    /// (`=RC[-1]*2`), so one text over a range is the same relative formula in every cell.
    fn put_formula_r1c1(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.formula_put(target, call, true, FormulaForm::Legacy)
    }
    fn formula_put(
        &self,
        target: &ObjectRef,
        call: &Call<'_>,
        r1c1: bool,
        form: FormulaForm,
    ) -> Reply {
        // An array of arrays writes nothing and raises no error (Q16).
        if matches!(call.args.last(), Some(AutoValue::Array(a))
            if a.values.iter().any(|v| matches!(v, AutoValue::Array(_))))
        {
            return Ok(AutoValue::Empty);
        }
        self.with_linked_files(|| self.mutate_locked_areas(target, call, |session, range| {
            if call.args.len() != 1 {
                return Err(geometry::bad_count());
            }
            let areas = range.areas();
            let region = session.host().entry_environment().profile.filter(|_| call.member.name.ends_with("Local"));
            // A value that is no text has no separators of the region yet.
            let entry_of = |value: &AutoValue| -> Result<ProgramEntry, AutoError> {
                // A Double or a Single is stored whole, as Range.Value stores it (Excel 16.0.20729).
                let number = match value {
                    AutoValue::R8(number) => Some(*number),
                    AutoValue::R4(number) => Some(f64::from(*number)),
                    _ => None,
                };
                let number = number.map(super::mutation::put_number).transpose()?;
                let entry = match number {
                    Some(number) => number_text_15(number.get()),
                    None => Self::entry_of(value)?,
                };
                let text = match region {
                    Some(region) if matches!(value, AutoValue::R4(_) | AutoValue::R8(_) | AutoValue::Currency(_)) => {
                        entry.replace('.', region.decimal_separator)
                    }
                    _ => entry,
                };
                Ok(ProgramEntry { text, number })
            };
            // The entries that repeat another cell's formula, with that cell.
            let mut moved = Vec::new();
            let mut entries = match call.arg(0) {
                AutoValue::Array(a) => {
                    let (rows, columns) = a.grid_size();
                    if u64::from(rows) * u64::from(columns) != a.values.len() as u64 {
                        return Err(geometry::type_mismatch());
                    }
                    let one_dimension = matches!(a.shape, calc_object_model::AutoArrayShape::Vector { .. });
                    let mut entries = Vec::new();
                    for (index, area) in areas.iter().enumerate() {
                        for at in calc_func::area_cells(*area) {
                            let (row, column) = (at.row() - area.first().row(), at.column() - area.first().column());
                            let entry = match laid(rows, columns, one_dimension, index, row, column) {
                                Some([(from, across), (down, right)]) => {
                                    let entry = entry_of(&a.values[(from * columns + across) as usize])?;
                                    if entry.text.starts_with('=') && !r1c1 && (down, right) != (row, column) {
                                        let first = CellKey::new(at.sheet(), area.first().row() + down, area.first().column() + right)
                                            .map_err(|_| geometry::type_mismatch())?;
                                        moved.push((entries.len(), first));
                                    }
                                    entry
                                }
                                None => "#N/A".into(),
                            };
                            entries.push((GridArea::cell(at), entry));
                        }
                    }
                    entries
                }
                other => {
                    let entry = entry_of(other)?;
                    areas.iter().map(|area| (*area, entry.clone())).collect()
                }
            };
            if call.member.name.ends_with("Local") {
                for (_, ProgramEntry { text, .. }) in &mut entries {
                    *text = local_text::read(region, text)
                        .ok_or_else(|| AutoError::excel(1004, "Application-defined or object-defined error"))?;
                }
            }
            for (index, first) in moved {
                let (cells, ProgramEntry { text: entry, .. }) = &mut entries[index];
                let relative = convert_text(session.host().model(), entry, first, false)?;
                *entry = convert_text(session.host().model(), &relative, cells.first(), true)?;
            }
            if r1c1 {
                for (cells, ProgramEntry { text: entry, .. }) in &mut entries {
                    if entry.starts_with('=') {
                        // What looks like an A1 reference is a name here: `=RC[-1]+A1` becomes `=B5+'A1'` (Excel 16.0.20729).
                        let read = calc_engine::read_entry_in_r1c1(session.host().model(), &entry[1..], cells.first());
                        let read = format!("={}", read.ok_or_else(|| AutoError::excel(1004, "Application-defined or object-defined error"))?);
                        // One with such a name reads in R1C1 only, and is entered so.
                        if !crate::entry::reads_in_r1c1_only(&read) {
                            *entry = read;
                        }
                    }
                }
            } else if !matches!(call.arg(0), AutoValue::Array(_)) {
                // One text for several areas is relative to the first cell of the first one.
                for (cells, ProgramEntry { text: entry, .. }) in entries.iter_mut().skip(1).filter(|(_, entry)| entry.text.starts_with('=')) {
                    let relative = convert_text(session.host().model(), entry, areas[0].first(), false)?;
                    *entry = convert_text(session.host().model(), &relative, cells.first(), true)?;
                }
            }
            Ok(SessionCommand::EnterEntries { entries, form, regional: call.member.name.ends_with("Local") })
        }))
    }
}

/// Which element of an array of `rows` by `columns` the cell at `row` and `column` of area number `area` gets, for
/// `Range.Value` and `Range.Formula` alike. One row stands in every row and one column in every column; what an
/// array of more does not reach is `None` (#N/A). From the second area on, a one-row array of two dimensions runs
/// down the area and a one-column array across it (Excel's answers in fixtures/filters-and-sheets).
/// Behind it the row and column of the first cell with that element: a formula there moves along to the cells that
/// repeat it (fixtures/several-areas).
pub(super) fn laid(rows: u32, columns: u32, one_dimension: bool, area: usize, row: u32, column: u32) -> Option<[(u32, u32); 2]> {
    let turned = area > 0 && !one_dimension && (rows == 1) != (columns == 1);
    let (row, column) = if turned { (column, row) } else { (row, column) };
    let (row, column) = (if rows == 1 { 0 } else { row }, if columns == 1 { 0 } else { column });
    let first = if turned { (column, row) } else { (row, column) };
    (row < rows && column < columns).then_some([(row, column), first])
}

/// `Range.Formula` of a cell, for a worksheet function that runs.
fn formula_while_calculating(
    context: &mut dyn calc_func::UserFunctionContext,
    root: &calc_doc_model::ModelRoot,
    mut at: CellKey,
    r1c1: bool,
    formula2: bool,
) -> Reply {
    if let Some(array) = root.array_containing(at)
        && array.kind() == ArrayKind::Legacy
    {
        at = array.anchor();
    }
    match root.cell(at) {
        Some(CellInput::Text(text)) => Ok(AutoValue::Text(text.text().clone())),
        input @ Some(CellInput::Formula(formula)) => {
            let entry = crate::search::entry_text(input);
            let text = normalise_formula(&entry, &stored_add_in_names(&entry));
            let shown = if formula2 {
                let shown = formula2_source(&text, formula.form(), Some(root), at)?;
                if r1c1 { convert_text(root, &shown, at, false)? } else { shown }
            } else if r1c1 {
                convert_text(root, &text, at, false)?
            } else {
                legacy_source(&text, formula.form(), Some(root), at)
            };
            Ok(AutoValue::text(&shown))
        }
        input @ Some(_) => Ok(AutoValue::text(&constant_entry_text(input))),
        // What a formula, a data table or a PivotTable elsewhere shows here is not in the document.
        None => match context.values_of(&ReferenceLike::cell(at)) {
            Ok(value) if value.is_empty() => Ok(AutoValue::text("")),
            Ok(_) => Err(AutoError::not_modelled("Range.Formula of a cell that another one fills, inside a worksheet invocation", FORMULA_OWNER)),
            Err(why) => Err(AutoError::not_modelled(why, FORMULA_OWNER)),
        },
    }
}

/// `Range.Text` in a worksheet function: item 53 of GET.CELL for each cell, which the formula then depends on.
fn texts_while_calculating(context: &mut dyn calc_func::UserFunctionContext, area: GridArea) -> Reply {
    let mut shared: Option<calc_value::ExcelText> = None;
    for at in calc_func::area_cells(area) {
        let cell = ReferenceLike::cell(at);
        let failed = |why: String| AutoError::not_modelled(format!("Range.Text inside a worksheet function: {why}"), FORMULA_OWNER);
        context.values_of(&cell).map_err(failed)?;
        let shown = context
            .information(calc_xll_values::XLF_GET_CELL, &[CalcValue::number(53.0), CalcValue::reference(cell)], Some(area.sheet()))
            .map_err(|(_, why)| failed(why))?;
        let shown = match shown.core_ref() {
            CoreRef::Text(text) => text.clone(),
            _ => calc_value::ExcelText::from_utf16_code_units(Vec::new()),
        };
        match &shared {
            Some(first) if *first != shown => return Ok(AutoValue::Null),
            Some(_) => {}
            None => shared = Some(shown),
        }
    }
    Ok(shared.map_or_else(|| AutoValue::text(""), AutoValue::Text))
}

/// The text `text` of a cell's formula ([`formula_entry_text`]) as `Range.Formula` gives it: without the prefixes and the
/// calls that only a file has.
fn legacy_source(text: &str, form: FormulaForm, root: Option<&calc_doc_model::ModelRoot>, at: CellKey) -> String {
    let shown = calc_fml::assist::display_formula_functions(&calc_fml::eval::display_legacy_formula(text));
    let shown = match form {
        FormulaForm::Legacy => calc_fml::eval::without_lambda_intersections(&shown).unwrap_or(shown),
        FormulaForm::Dynamic => shown,
    };
    match root {
        Some(root) => crate::shown::table_references(root, at, shown),
        None => shown,
    }
}

/// The text in which `Range.Find` and `Range.Replace` look in the cell `at`: that of `Range.Formula`, or with `formula2` that
/// of `Range.Formula2`. Behind it whether it is the latter: for some formulas we can't give it.
pub(crate) fn sought_by_macros(host: &crate::HostState, at: CellKey, input: Option<&CellInput>, own: &[String], formula2: bool) -> (String, bool) {
    let text = formula_entry_text(input, own);
    let Some(CellInput::Formula(formula)) = input else { return (text, formula2) };
    let model = host.model();
    let second = if formula2 { formula2_source(&text, formula.form(), Some(model), at).ok() } else { None };
    let known = second.is_some();
    (calc_engine::shown_books(model, second.unwrap_or_else(|| legacy_source(&text, formula.form(), Some(model), at)), true), known)
}

/// Show the authored formula through Excel's array-evaluation readback.
fn formula2_source(
    text: &str,
    form: FormulaForm,
    root: Option<&calc_doc_model::ModelRoot>,
    at: CellKey,
) -> Result<String, AutoError> {
    let refuse = || AutoError::not_modelled("Range.Formula2 formula translation", FORMULA_OWNER);
    let shown = match root {
        Some(root) => crate::shown::shown_without_intersections(root, at, text),
        None => calc_fml::assist::display_formula(text),
    };
    let tree = calc_fml::parse_formula(&shown);
    if tree.tokens().iter().any(|token| {
        token.text().eq_ignore_ascii_case("_xlfn.SINGLE")
            || token.text().eq_ignore_ascii_case("_xlfn.ANCHORARRAY")
    }) {
        return Err(refuse());
    }
    if form == FormulaForm::Dynamic {
        return Ok(shown);
    }
    crate::shown::explicit_intersections(root, at, &shown)
    .ok_or_else(refuse)
}

/// The model of a session read, when the access is one.
/// What `Range.Formula` answers for a cell that holds no formula (see `range_formula`).
pub(super) fn constant_entry_text(input: Option<&CellInput>) -> String {
    match input {
        None => String::new(),
        Some(CellInput::Number(n)) => number_text_15(n.get()),
        Some(CellInput::Text(t)) => t.text().to_string_lossy(),
        Some(CellInput::Logical(b)) => if *b { "TRUE" } else { "FALSE" }.to_owned(),
        Some(CellInput::Error(code)) => code.excel_spelling().to_owned(),
        Some(CellInput::Formula(_)) => unreachable!("a formula is spelled by the caller"),
    }
}

/// The functions add-ins registered, each in the case of its registration.
pub(crate) fn own_function_names(host: &crate::HostState) -> Vec<String> {
    host.user_function_descriptors().into_iter().map(|own| own.name).collect()
}

/// The XLL functions that the stored `formula` calls, for a caller that cannot see which XLLs are loaded: one that
/// is not loaded loses its `_xll.` too.
fn stored_add_in_names(formula: &str) -> Vec<String> {
    let ends = |c: char| !(c.is_ascii_alphanumeric() || matches!(c, '_' | '.'));
    formula.split("_xll.").skip(1).filter_map(|rest| rest.split(ends).next()).map(str::to_owned).collect()
}

/// The text of a cell's formula as `Range.Formula` gives it (canonical case, no spaces around `:`).
pub(super) fn formula_entry_text(input: Option<&CellInput>, own: &[String]) -> String {
    match input {
        Some(CellInput::Formula(_)) => normalise_formula(&crate::search::entry_text(input), own),
        other => constant_entry_text(other),
    }
}

/// The formula of the cell that calls the running function, as PyXLL reads it for a function that is calculated again when
/// the workbook opens: with the functions of the loaded add-ins under their own names, which the document does not know.
fn own_formula(
    context: &mut dyn calc_func::UserFunctionContext,
    area: GridArea,
    call: &Call<'_>,
    r1c1: bool,
) -> Option<AutoValue> {
    let at = context.caller()?;
    if area != GridArea::cell(at) || call.member.name.ends_with("Local") {
        return None;
    }
    let reference = CalcValue::reference(ReferenceLike::cell(at));
    let mut ask = |function, operands: &[CalcValue]| context.information(function, operands, Some(at.sheet())).ok();
    let text = if call.member.name.starts_with("Formula2") {
        // Item 6 of GET.CELL is what the formula bar shows, in the R1C1 form when the person chose that.
        let bar_r1c1 = ask(calc_xll_values::XLF_GET_WORKSPACE, &[CalcValue::number(4.)])?.as_logical()?;
        if bar_r1c1 != r1c1 {
            return None;
        }
        ask(calc_xll_values::XLF_GET_CELL, &[CalcValue::number(6.), reference])?
    } else {
        let own = ask(super::information::ORDINARY_FORMULA, &[reference.clone()])?;
        if r1c1 {
            own
        } else {
            let (from, to) = (CalcValue::logical(false), CalcValue::logical(true));
            ask(calc_xll_values::XLF_FORMULA_CONVERT, &[own, from, to, CalcValue::missing(), reference])?
        }
    };
    let text = text.as_text()?.to_string_lossy();
    text.starts_with('=').then(|| AutoValue::text(&text))
}

fn access_model<'a>(access: &'a Access<'_>) -> Option<&'a calc_doc_model::ModelRoot> {
    match access {
        Access::Session(session, _) => Some(session.host().model()),
        Access::Invocation(_) => None,
    }
}

/// A formula entry (leading `=`) spelled in the other notation for the cell `at`: `to_a1` reads R1C1 and
/// writes A1 (the document holds A1), otherwise it reads A1 and writes R1C1. A text that does not parse is
/// Excel's 1004.
pub(super) fn convert_text(
    root: &calc_doc_model::ModelRoot,
    entry: &str,
    at: CellKey,
    to_a1: bool,
) -> Result<String, AutoError> {
    use calc_fml::reference::ReferenceNotation::{A1, R1C1};
    let (from, to) = if to_a1 { (R1C1, A1) } else { (A1, R1C1) };
    let body = entry.strip_prefix('=').unwrap_or(entry);
    calc_engine::convert_formula_notation(root, body, at, from, to)
        .map(|text| format!("={text}"))
        .ok_or_else(|| AutoError::excel(1004, "Application-defined or object-defined error"))
}

/// A number as Excel's `Range.Formula` writes it: 15 significant digits, trailing zeros dropped, scientific
/// (`1.5E-10`, `1E+15`) from 1E+15 and below 1E-9.
fn number_text_15(n: f64) -> String {
    number_digits(n, -9..15)
}

/// A number as Excel's cell editor writes it: [`number_text_15`], written out up to 1E+20, and from 1E-19 where that
/// takes 19 decimals or fewer (docs/research/formula-bar-2026-12-23).
pub(crate) fn edited_digits(n: f64) -> String {
    let written_out = number_digits(n, -19..21);
    match written_out.split_once('.') {
        Some((_, decimals)) if decimals.len() > 19 && !decimals.contains('E') => number_digits(n, 0..21),
        _ => written_out,
    }
}

/// [`number_text_15`], written out where the power of ten is within `written_out`.
fn number_digits(n: f64, written_out: std::ops::Range<i32>) -> String {
    if n == 0.0 {
        return "0".to_owned();
    }
    let scientific = format!("{:.14e}", n.abs());
    let (mantissa, exponent) = scientific.split_once('e').expect("a rust exponent");
    let exponent: i32 = exponent.parse().expect("an exponent");
    let digits: String = mantissa.chars().filter(char::is_ascii_digit).collect();
    let digits = digits.trim_end_matches('0');
    let digits = if digits.is_empty() { "0" } else { digits };
    let sign = if n < 0.0 { "-" } else { "" };
    if !written_out.contains(&exponent) {
        let (first, rest) = digits.split_at(1);
        let fraction = if rest.is_empty() {
            String::new()
        } else {
            format!(".{rest}")
        };
        return format!(
            "{sign}{first}{fraction}E{}{:02}",
            if exponent < 0 { '-' } else { '+' },
            exponent.abs()
        );
    }
    if exponent >= 0 {
        let integer_digits = exponent as usize + 1;
        let padded = format!("{digits:0<integer_digits$}");
        let (integer, fraction) = padded.split_at(integer_digits);
        if fraction.is_empty() {
            format!("{sign}{integer}")
        } else {
            format!("{sign}{integer}.{fraction}")
        }
    } else {
        format!("{sign}0.{}{digits}", "0".repeat((-exponent - 1) as usize))
    }
}

/// A formula as Excel hands it back (dc-piw0.10 Q16): function names and references in capitals, no spaces
/// around `:`, everything else (spaces inside parentheses, text, quoted names) as typed. A function an add-in
/// registered (`own`) has the case of its registration: PyXLL looks for it by that.
fn normalise_formula(text: &str, own: &[String]) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let (mut i, mut quote) = (0, None::<char>);
    while i < chars.len() {
        let c = chars[i];
        if let Some(q) = quote {
            out.push(c);
            if c == q {
                quote = None;
            }
            i += 1;
            continue;
        }
        match c {
            '"' | '\'' => {
                quote = Some(c);
                out.push(c);
                i += 1;
            }
            ':' => {
                while out.ends_with(' ') {
                    out.pop();
                }
                out.push(':');
                i += 1;
                while chars.get(i) == Some(&' ') {
                    i += 1;
                }
            }
            c if c.is_ascii_alphabetic() || c == '$' || c == '_' => {
                let start = i;
                while i < chars.len()
                    && (chars[i].is_ascii_alphanumeric() || matches!(chars[i], '$' | '_' | '.'))
                {
                    i += 1;
                }
                let word: String = chars[start..i].iter().collect();
                let reference = word.trim_start_matches('$');
                let letters = reference
                    .chars()
                    .take_while(char::is_ascii_alphabetic)
                    .count();
                let after = reference[letters..].trim_start_matches('$');
                let cell_like = (1..=3).contains(&letters)
                    && !after.is_empty()
                    && after.chars().all(|c| c.is_ascii_digit());
                let function = chars.get(i) == Some(&'(');
                // A file writes `_xll.` before an XLL's function; it is shown under its own name while the XLL is loaded.
                let bare = calc_catalogue::strip_ascii_prefix(&word, "_xll.").unwrap_or(&word);
                let registered = own.iter().find(|name| function && name.eq_ignore_ascii_case(bare));
                out.push_str(&if let Some(name) = registered {
                    name.clone()
                } else if cell_like || function {
                    word.to_ascii_uppercase()
                } else {
                    word
                });
            }
            c => {
                out.push(c);
                i += 1;
            }
        }
    }
    out
}

/// Whether a number with narrow marks in it, as the dashes of a date, takes no more room than `width` digits (dc-3zb90).
fn narrower(text: &str, width: f64) -> bool {
    // Pixels of the default font, where a digit takes seven.
    let ink: Option<i32> = text.bytes().map(calc_session_types::metrics::normal_label_advance).sum();
    text.contains(['-', '/', ':', '.', ',', ' ']) && ink.is_some_and(|ink| f64::from(ink) <= width * 7.)
}

/// General fitted to a column of `fits` characters: the decimals shrink until the number fits, then it goes
/// scientific, then it is as many `#` as fit.
fn fit_general(decimal: &str, n: f64, general: String, fits: usize) -> String {
    let count = |s: &str| s.chars().count();
    if count(&general) <= fits || fits == 0 {
        return general;
    }
    if n.abs() < 1e11 {
        for decimals in (0..=15usize).rev() {
            let mut text = format!("{n:.decimals$}");
            if text.contains('.') {
                text = text.trim_end_matches('0').trim_end_matches('.').to_owned();
            }
            let text = text.replace('.', decimal);
            if count(&text) <= fits && !(text == "0" && n != 0.0) {
                return text;
            }
        }
    }
    for digits in (0..=14usize).rev() {
        let raw = format!("{:.digits$e}", n);
        let (mantissa, exponent) = raw.split_once('e').expect("a rust exponent");
        let exponent: i32 = exponent.parse().expect("an exponent");
        let mantissa = if mantissa.contains('.') {
            mantissa.trim_end_matches('0').trim_end_matches('.')
        } else {
            mantissa
        };
        let text = format!(
            "{}E{}{:02}",
            mantissa.replace('.', decimal),
            if exponent < 0 { '-' } else { '+' },
            exponent.abs()
        );
        if count(&text) <= fits {
            return text;
        }
    }
    "#".repeat(fits)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn numbers_read_back_with_fifteen_significant_digits() {
        for (n, want) in [
            (10.0, "10"),
            (0.1, "0.1"),
            (1.0 / 3.0, "0.333333333333333"),
            (44927.0, "44927"),
            (1234567.891, "1234567.891"),
            (-2.5, "-2.5"),
            (1e15, "1E+15"),
            (123456789012345678.0, "1.23456789012346E+17"),
            (1.5e-10, "1.5E-10"),
            (0.00001, "0.00001"),
            (100000000000000.0, "100000000000000"),
        ] {
            assert_eq!(number_text_15(n), want, "{n}");
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn formulas_read_back_in_capitals_without_spaces_around_the_range_operator() {
        for (typed, want) in [
            ("=sum( a1 : a2 )", "=SUM( A1:A2 )"),
            ("=A1*2", "=A1*2"),
            ("=sum($a$1:b2)+x", "=SUM($A$1:B2)+x"),
            ("=\"a b : c\"&a1", "=\"a b : c\"&A1"),
            ("='My Sheet'!a1", "='My Sheet'!A1"),
        ] {
            assert_eq!(normalise_formula(typed, &[]), want, "{typed}");
        }
        assert_eq!(normalise_formula("=SUM(MY_ticks(a1))", &["my_Ticks".to_owned()]), "=SUM(my_Ticks(A1))");
        let stored = "=sum(_xll.my_Ticks(a1),_xll.Own.Total(2))";
        assert_eq!(normalise_formula(stored, &stored_add_in_names(stored)), "=SUM(my_Ticks(A1),Own.Total(2))");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn general_shrinks_to_the_column_then_goes_scientific_then_hashes() {
        let third = 1.0 / 3.0;
        assert_eq!(
            fit_general(".", third, "0.333333333".into(), 10),
            "0.33333333"
        );
        assert_eq!(fit_general(".", third, "0.333333333".into(), 3), "0.3");
        assert_eq!(fit_general(".", 10.0, "10".into(), 8), "10");
        assert_eq!(
            fit_general(".", 123456789012.0, "123456789012".into(), 8),
            "1.23E+11"
        );
        assert_eq!(
            fit_general(".", 123456789012.0, "123456789012".into(), 2),
            "##"
        );
    }
}
