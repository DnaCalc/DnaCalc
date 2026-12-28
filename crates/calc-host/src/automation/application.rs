//! Application state flags that need no workbook: `Application.ScreenUpdating`.
use super::*;
use crate::SessionCommand;
use crate::facts::EXCEL_OPERATING_SYSTEM;
use calc_object_model::{FileDialog, file_types};
use crate::runtime::app_state::{CancelKey, MultiThreaded};

/// The calculation engine version the captures record (`calcId`).
const EXCEL_CALCULATION_VERSION: i32 = crate::state::CALCULATION_ENGINE as i32;

fn excel_error() -> AutoError {
    AutoError::excel(1004, "Application-defined or object-defined error")
}
fn excel_no_args(call: &Call<'_>) -> Result<(), AutoError> {
    if call.args.is_empty() {
        Ok(())
    } else {
        Err(excel_error())
    }
}

fn optional_dialog_text(value: &AutoValue) -> Result<Option<String>, AutoError> {
    match value {
        AutoValue::Missing | AutoValue::Empty | AutoValue::Bool(false) => Ok(None),
        AutoValue::Text(_) => Ok(value.as_text()),
        _ => Err(geometry::type_mismatch()),
    }
}

fn dialog_number(value: &AutoValue) -> Result<f64, AutoError> {
    match value {
        AutoValue::I2(v) => Ok(f64::from(*v)),
        AutoValue::I4(v) => Ok(f64::from(*v)),
        AutoValue::R4(v) => Ok(f64::from(*v)),
        AutoValue::R8(v) => Ok(*v),
        AutoValue::Text(_) => value.as_text().and_then(|text| text.trim().parse().ok()).ok_or_else(geometry::type_mismatch),
        _ => Err(geometry::type_mismatch()),
    }
}

/// A worksheet's name as a reference writes it, in quotes where it needs them.
pub(super) fn quoted_sheet(sheet: &str) -> String {
    if calc_func::sheet_name_needs_quotes(sheet) {
        format!("'{}'", sheet.replace('\'', "''"))
    } else {
        sheet.to_owned()
    }
}

/// `areas` of the worksheet `sheet` as reference text: `'Q1 data'!$A$1:$B$2,'Q1 data'!$D$4`.
pub fn qualified_address(sheet: &str, areas: &[GridArea]) -> String {
    let quoted = quoted_sheet(sheet);
    let areas: Vec<_> = areas.iter().map(|area| format!("{quoted}!{}", crate::print_members::area_text(area))).collect();
    areas.join(",")
}

impl WorkbookAutomation {
    pub(super) fn register_application(handlers: &mut Handlers<Self>) {
        handlers.on(
            "Application",
            "ScreenUpdating",
            InvokeKind::Get,
            Self::get_screen_updating,
        );
        handlers.on(
            "Application",
            "ScreenUpdating",
            InvokeKind::Put,
            Self::put_screen_updating,
        );
        handlers.on(
            "Application",
            "DisplayAlerts",
            InvokeKind::Get,
            Self::get_display_alerts,
        );
        handlers.on(
            "Application",
            "DisplayAlerts",
            InvokeKind::Put,
            Self::put_display_alerts,
        );
        handlers.on(
            "Application",
            "EnableCancelKey",
            InvokeKind::Get,
            Self::get_enable_cancel_key,
        );
        handlers.on(
            "Application",
            "EnableCancelKey",
            InvokeKind::Put,
            Self::put_enable_cancel_key,
        );
        handlers.on(
            "Application",
            "CutCopyMode",
            InvokeKind::Get,
            Self::get_cut_copy_mode,
        );
        handlers.on(
            "Application",
            "CutCopyMode",
            InvokeKind::Put,
            Self::put_cut_copy_mode,
        );
        handlers.on(
            "Application",
            "StatusBar",
            InvokeKind::Get,
            Self::get_status_bar,
        );
        handlers.on(
            "Application",
            "StatusBar",
            InvokeKind::Put,
            Self::put_status_bar,
        );
        handlers.on("Application", "Caption", InvokeKind::Get, Self::get_caption);
        handlers.on("Application", "Caption", InvokeKind::Put, Self::put_caption);
        handlers.on("Application", "ReferenceStyle", InvokeKind::Get, Self::get_reference_style);
        handlers.on("Application", "ReferenceStyle", InvokeKind::Put, Self::put_reference_style);
        handlers.on("Application", "Cursor", InvokeKind::Get, Self::get_cursor);
        handlers.on("Application", "Cursor", InvokeKind::Put, Self::put_cursor);
        handlers.on("Application", "Build", InvokeKind::Get, Self::get_build);
        handlers.on(
            "Application",
            "Calculation",
            InvokeKind::Get,
            Self::get_calculation,
        );
        handlers.on(
            "Application",
            "Calculation",
            InvokeKind::Put,
            Self::put_calculation,
        );
        handlers.on(
            "Application",
            "CalculationVersion",
            InvokeKind::Get,
            Self::get_calculation_version,
        );
        handlers.on(
            "Application",
            "OperatingSystem",
            InvokeKind::Get,
            Self::get_operating_system,
        );
        handlers.on(
            "Application",
            "PathSeparator",
            InvokeKind::Get,
            Self::get_path_separator,
        );
        handlers.on(
            "Application",
            "DefaultFilePath",
            InvokeKind::Get,
            Self::get_default_file_path,
        );
        handlers.on(
            "Application",
            "DefaultFilePath",
            InvokeKind::Put,
            Self::put_default_file_path,
        );
        handlers.on(
            "Application",
            "DefaultSaveFormat",
            InvokeKind::Get,
            Self::get_default_save_format,
        );
        handlers.on(
            "Application",
            "GetOpenFilename",
            InvokeKind::Method,
            Self::get_open_filename,
        );
        handlers.on("Application", "InputBox", InvokeKind::Method, Self::input_box);
        handlers.on(
            "Application",
            "GetSaveAsFilename",
            InvokeKind::Method,
            Self::get_save_as_filename,
        );
        handlers.on(
            "Application",
            "CalculateBeforeSave",
            InvokeKind::Get,
            Self::get_calculate_before_save,
        );
        handlers.on(
            "Application",
            "CalculateBeforeSave",
            InvokeKind::Put,
            Self::put_calculate_before_save,
        );
        handlers.on(
            "Workbook",
            "PrecisionAsDisplayed",
            InvokeKind::Put,
            Self::put_precision_as_displayed,
        );
        handlers.on(
            "Application",
            "Iteration",
            InvokeKind::Get,
            Self::get_iteration,
        );
        handlers.on(
            "Application",
            "Iteration",
            InvokeKind::Put,
            Self::put_iteration,
        );
        handlers.on(
            "Application",
            "MaxIterations",
            InvokeKind::Get,
            Self::get_max_iterations,
        );
        handlers.on(
            "Application",
            "MaxIterations",
            InvokeKind::Put,
            Self::put_max_iterations,
        );
        handlers.on(
            "Application",
            "MaxChange",
            InvokeKind::Get,
            Self::get_max_change,
        );
        handlers.on(
            "Application",
            "MaxChange",
            InvokeKind::Put,
            Self::put_max_change,
        );
        handlers.on("Workbook", "Date1904", InvokeKind::Get, Self::get_date1904);
        handlers.on("Workbook", "Date1904", InvokeKind::Put, |m, _, c| {
            let [value] = c.args.as_slice() else { return Err(geometry::bad_count()) };
            m.settle_setting("Workbook.Date1904", crate::SessionCommand::SetDate1904(geometry::boolean(value)?))?;
            Ok(AutoValue::Empty)
        });
        handlers.on(
            "Application",
            "InchesToPoints",
            InvokeKind::Method,
            Self::inches_to_points,
        );
        handlers.on(
            "Workbook",
            "PrecisionAsDisplayed",
            InvokeKind::Get,
            Self::get_precision_as_displayed,
        );
        handlers.on(
            "Application",
            "CalculationState",
            InvokeKind::Get,
            Self::get_calculation_state,
        );
        handlers.on(
            "Application",
            "MultiThreadedCalculation",
            InvokeKind::Get,
            Self::get_multithreaded,
        );
        handlers.on(
            "MultiThreadedCalculation",
            "Enabled",
            InvokeKind::Get,
            Self::get_mtc_enabled,
        );
        handlers.on(
            "MultiThreadedCalculation",
            "Enabled",
            InvokeKind::Put,
            Self::put_mtc_enabled,
        );
        handlers.on(
            "MultiThreadedCalculation",
            "ThreadMode",
            InvokeKind::Get,
            Self::get_mtc_mode,
        );
        handlers.on(
            "MultiThreadedCalculation",
            "ThreadMode",
            InvokeKind::Put,
            Self::put_mtc_mode,
        );
        handlers.on(
            "MultiThreadedCalculation",
            "ThreadCount",
            InvokeKind::Get,
            Self::get_mtc_count,
        );
        handlers.on(
            "MultiThreadedCalculation",
            "ThreadCount",
            InvokeKind::Put,
            Self::put_mtc_count,
        );
    }

    /// `Application.InchesToPoints(Inches)`: 72 points to the inch.
    fn inches_to_points(&self, _: &ObjectRef, call: &Call<'_>) -> Reply {
        let [inches] = call.args.as_slice() else {
            return Err(geometry::bad_count());
        };
        let inches = match inches {
            AutoValue::I2(v) => f64::from(*v),
            AutoValue::I4(v) => f64::from(*v),
            AutoValue::R4(v) => f64::from(*v),
            AutoValue::R8(v) => *v,
            AutoValue::Bool(v) => {
                if *v {
                    -1.0
                } else {
                    0.0
                }
            }
            AutoValue::Text(_) => inches
                .as_text()
                .and_then(|t| t.trim().parse::<f64>().ok())
                .filter(|n| n.is_finite())
                .ok_or_else(geometry::type_mismatch)?,
            _ => return Err(geometry::type_mismatch()),
        };
        if !inches.is_finite() {
            return Err(geometry::type_mismatch());
        }
        Ok(AutoValue::R8(inches * 72.0))
    }

    /// `Application.CalculationVersion`: the calculation engine version the captures record.
    fn get_calculation_version(&self, _: &ObjectRef, call: &Call<'_>) -> Reply {
        excel_no_args(call)?;
        Ok(AutoValue::I4(EXCEL_CALCULATION_VERSION))
    }

    /// `Application.OperatingSystem`: the string the captured Excel reports.
    fn get_operating_system(&self, _: &ObjectRef, call: &Call<'_>) -> Reply {
        excel_no_args(call)?;
        Ok(AutoValue::text(EXCEL_OPERATING_SYSTEM))
    }

    fn get_path_separator(&self, _: &ObjectRef, call: &Call<'_>) -> Reply {
        excel_no_args(call)?;
        Ok(AutoValue::text(self.host.path_separator()))
    }

    fn get_default_save_format(&self, _: &ObjectRef, call: &Call<'_>) -> Reply {
        excel_no_args(call)?;
        // CalcDoc creates new workbooks as XLSX (xlOpenXMLWorkbook).
        Ok(AutoValue::I4(51))
    }

    fn get_default_file_path(&self, _: &ObjectRef, call: &Call<'_>) -> Reply {
        excel_no_args(call)?;
        if let Some(path) = self.runtime().app.default_file_path.borrow().as_deref() {
            return Ok(AutoValue::text(path));
        }
        if let Some(path) = self.host.default_file_path() {
            return Ok(AutoValue::text(path));
        }
        Err(AutoError::not_modelled(call.label(), "dc-0uw7j"))
    }

    fn put_default_file_path(&self, _: &ObjectRef, call: &Call<'_>) -> Reply {
        self.with_write(|_| {
            if call.args.len() != 1 {
                return Err(excel_error());
            }
            let text = call.arg(0).as_text().ok_or_else(geometry::type_mismatch)?;
            let trimmed = text.trim();
            if trimmed.is_empty() {
                return Err(AutoError::excel(
                    1004,
                    "Unable to set the DefaultFilePath property of the Application class",
                ));
            }
            let normalized = if trimmed.len() > 3 && trimmed.ends_with('\\') {
                trimmed.trim_end_matches('\\').to_owned()
            } else {
                trimmed.to_owned()
            };
            *self.runtime().app.default_file_path.borrow_mut() = Some(normalized);
            Ok(AutoValue::Empty)
        })
    }

    /// `Application.GetOpenFilename(FileFilter, FilterIndex, Title, ButtonText, MultiSelect)`
    /// (Microsoft Learn, Application.GetOpenFilename method).
    fn get_open_filename(&self, _: &ObjectRef, call: &Call<'_>) -> Reply {
        let multi_select = match call.arg(4) {
            AutoValue::Missing | AutoValue::Empty => false,
            other => geometry::boolean(other)?,
        };
        let picked = self.pick_files(call, [0, 1, 2], FileDialog { save: false, multi_select, ..Default::default() })?;
        Ok(match picked.as_deref() {
            None | Some([]) => AutoValue::Bool(false),
            Some(paths) if multi_select => {
                AutoValue::Array(Box::new(AutoArray::vector(1, paths.iter().map(|path| AutoValue::text(path)).collect())))
            }
            Some([path, ..]) => AutoValue::text(path),
        })
    }

    /// The dialog whose file types, first type and title are the arguments at `places`.
    fn pick_files(&self, call: &Call<'_>, places: [usize; 3], dialog: FileDialog) -> Result<Option<Vec<String>>, AutoError> {
        if call.args.len() > 5 {
            return Err(geometry::bad_count());
        }
        let [filter, index, title] = places.map(|place| call.arg(place));
        let types = file_types(optional_dialog_text(filter)?.as_deref()).ok_or_else(|| AutoError::excel(1004, ""))?;
        let type_index = match index {
            AutoValue::Missing | AutoValue::Empty => 1,
            other => dialog_number(other)? as usize,
        };
        // Excel shows the first type for an index outside the list.
        let type_index = if (1..=types.len()).contains(&type_index) { type_index as u32 } else { 1 };
        self.host.pick_files(&FileDialog { types, type_index, title: optional_dialog_text(title)?, ..dialog })
    }

    /// `Application.InputBox(Prompt, Title, Default, Left, Top, HelpFile, HelpContextID, Type)`
    /// (Microsoft Learn, Application.InputBox method).
    fn input_box(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.is_empty() || call.args.len() > 8 {
            return Err(geometry::bad_count());
        }
        let text = |index: usize| match call.arg(index) {
            AutoValue::Missing | AutoValue::Empty => Ok(None),
            AutoValue::Text(_) => Ok(call.arg(index).as_text()),
            AutoValue::Bool(value) => Ok(Some(if *value { "TRUE" } else { "FALSE" }.to_owned())),
            other => dialog_number(other).map(|number| Some(number.to_string())),
        };
        let number = |index: usize| match call.arg(index) {
            AutoValue::Missing | AutoValue::Empty => Ok(None),
            other => dialog_number(other).map(Some),
        };
        let default = match call.arg(2) {
            AutoValue::Object(ObjectRef {
                key: ObjectKey::Range(reference) | ObjectKey::RangeView { reference, .. },
                ..
            }) if self.owns_range(reference) => {
                let mut address = String::new();
                self.with_target(target, |access, meta| {
                    let reference = self.resolve(access, reference)?;
                    address = qualified_address(&sheet_name(meta, reference.sheet())?, reference.areas());
                    Ok(AutoValue::Empty)
                })?;
                Some(address)
            }
            _ => text(2)?,
        };
        let (left, top) = (number(3)?, number(4)?);
        let kinds = number(7)?.unwrap_or(2.0);
        if kinds.fract() != 0.0 || !(0.0..=127.0).contains(&kinds) || kinds as u16 & 32 != 0 {
            return Err(AutoError::excel(1004, ""));
        }
        let question = InputBoxQuestion {
            prompt: text(0)?.ok_or_else(geometry::type_mismatch)?,
            title: text(1)?,
            default,
            position: (left.is_some() || top.is_some()).then(|| (left.unwrap_or(0.0), top.unwrap_or(0.0))),
            help: text(5)?.map(|file| Ok::<_, AutoError>((file, number(6)?.unwrap_or(0.0) as i32))).transpose()?,
            type_mask: kinds as u16,
        };
        match self.host.input_box(&question)? {
            InputBoxAnswer::Cancelled => Ok(AutoValue::Bool(false)),
            InputBoxAnswer::Value(value) => Ok(value),
            InputBoxAnswer::Range(address) => {
                self.with_target(target, |access, meta| {
                    let Call { interface, member, lcid, .. } = *call;
                    let args = vec![AutoValue::text(&address)];
                    self.get_range(access, meta, None, &Call { interface, member, args, lcid })
                })
            }
        }
    }

    /// `Application.GetSaveAsFilename(InitialFilename, FileFilter, FilterIndex, Title, ButtonText)`
    /// (Microsoft Learn, Application.GetSaveAsFilename method).
    fn get_save_as_filename(&self, _: &ObjectRef, call: &Call<'_>) -> Reply {
        let suggested = optional_dialog_text(call.arg(0))?;
        let picked = self.pick_files(call, [1, 2, 3], FileDialog { save: true, suggested, ..Default::default() })?;
        Ok(picked.and_then(|paths| paths.into_iter().next()).map_or(AutoValue::Bool(false), |path| AutoValue::text(&path)))
    }

    /// Reads a setting: from the session, or inside a worksheet function call from the settings
    /// snapshot the evaluation carries (dc-oxh8w.52).
    fn session_read<T>(
        &self,
        what: &str,
        from_session: impl Fn(&HostSession) -> T,
        from_snapshot: impl Fn(&calc_func::AppSettings) -> T,
    ) -> Result<T, AutoError> {
        self.with_access(|access| match access {
            Access::Invocation(context) => context
                .user_view()
                .and_then(|view| view.settings)
                .map(|settings| from_snapshot(&settings))
                .ok_or_else(|| {
                    AutoError::not_modelled(
                        format!("{what} read inside a worksheet function call"),
                        "dc-1nbp.6",
                    )
                }),
            Access::Session(session, _) => Ok(from_session(session)),
        })
    }

    /// `Application.CalculateBeforeSave`: the `calcOnSave` the workbook's file carries.
    fn get_calculate_before_save(&self, _: &ObjectRef, call: &Call<'_>) -> Reply {
        excel_no_args(call)?;
        let value = self.session_read(
            "Application.CalculateBeforeSave",
            |s| s.host().calculate_before_save(),
            |n| n.calculate_before_save,
        )?;
        Ok(AutoValue::Bool(value))
    }

    /// `Application.CalculateBeforeSave = True/False`; a non-Boolean is 1004.
    fn put_calculate_before_save(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.mutate(target, call, |_, _| {
            if call.args.len() != 1 {
                return Err(excel_error());
            }
            Ok(SessionCommand::SetCalculateBeforeSave(geometry::boolean(
                call.arg(0),
            )?))
        })
    }

    /// `Workbook.PrecisionAsDisplayed = False` restores full-precision calculation using the
    /// workbook's stored values. True rounds the inputs and recalculates the workbook.
    fn put_precision_as_displayed(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.mutate_with_owner(target, call, "dc-oxh8w.64", |_, _| {
            if call.args.len() != 1 {
                return Err(excel_error());
            }
            Ok(if geometry::boolean(call.arg(0))? {
                SessionCommand::SetDisplayedPrecision
            } else {
                SessionCommand::SetFullPrecision
            })
        })
    }

    fn iteration_settings(
        &self,
        what: &str,
    ) -> Result<calc_doc_model::IterationSettings, AutoError> {
        self.session_read(
            what,
            |s| s.host().model().definitions().iteration(),
            |n| {
                calc_doc_model::IterationSettings::new(
                    n.iteration,
                    n.max_iterations,
                    f64::from_bits(n.max_change_bits),
                )
            },
        )
    }

    fn get_iteration(&self, _: &ObjectRef, call: &Call<'_>) -> Reply {
        excel_no_args(call)?;
        Ok(AutoValue::Bool(
            self.iteration_settings("Application.Iteration")?.enabled(),
        ))
    }

    fn get_max_iterations(&self, _: &ObjectRef, call: &Call<'_>) -> Reply {
        excel_no_args(call)?;
        let count = self
            .iteration_settings("Application.MaxIterations")?
            .max_iterations();
        Ok(AutoValue::I4(count as i32))
    }

    fn get_max_change(&self, _: &ObjectRef, call: &Call<'_>) -> Reply {
        excel_no_args(call)?;
        Ok(AutoValue::R8(
            self.iteration_settings("Application.MaxChange")?
                .max_change(),
        ))
    }

    /// An iteration setting changes through the document's one setting, so undo, save and the
    /// recalculation that follows see it.
    fn put_iteration_setting(
        &self,
        target: &ObjectRef,
        call: &Call<'_>,
        change: impl Fn(
            calc_doc_model::IterationSettings,
            &AutoValue,
        ) -> Result<calc_doc_model::IterationSettings, AutoError>,
    ) -> Reply {
        self.mutate(target, call, |session, _| {
            if call.args.len() != 1 {
                return Err(excel_error());
            }
            let current = session.host().model().definitions().iteration();
            Ok(SessionCommand::Edit {
                edits: vec![crate::CellEdit::SetIteration(change(current, call.arg(0))?)],
            })
        })
    }

    fn put_iteration(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.put_iteration_setting(target, call, |now, value| {
            let enabled = geometry::boolean(value)?;
            Ok(calc_doc_model::IterationSettings::new(
                enabled,
                now.max_iterations(),
                now.max_change(),
            ))
        })
    }

    /// Excel's Maximum Iterations box takes 1 to 32767.
    fn put_max_iterations(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.put_iteration_setting(target, call, |now, value| {
            let count = u32::try_from(geometry::integer(value)?)
                .ok()
                .filter(|n| (1..=32767).contains(n))
                .ok_or_else(|| {
                    AutoError::excel(
                        1004,
                        "Unable to set the MaxIterations property of the Application class",
                    )
                })?;
            Ok(calc_doc_model::IterationSettings::new(
                now.enabled(),
                count,
                now.max_change(),
            ))
        })
    }

    fn put_max_change(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.put_iteration_setting(target, call, |now, value| {
            let change = match value {
                AutoValue::I2(v) => f64::from(*v),
                AutoValue::I4(v) => f64::from(*v),
                AutoValue::R4(v) => f64::from(*v),
                AutoValue::R8(v) => *v,
                _ => return Err(geometry::type_mismatch()),
            };
            if !change.is_finite() || change < 0.0 {
                return Err(AutoError::excel(
                    1004,
                    "Unable to set the MaxChange property of the Application class",
                ));
            }
            Ok(calc_doc_model::IterationSettings::new(
                now.enabled(),
                now.max_iterations(),
                change,
            ))
        })
    }

    /// `Workbook.Date1904`: whether the workbook counts its dates from 1904.
    fn get_date1904(&self, _: &ObjectRef, call: &Call<'_>) -> Reply {
        excel_no_args(call)?;
        let value = self.session_read(
            "Workbook.Date1904",
            |s| s.host().declared_date1904(),
            |n| n.date1904,
        )?;
        Ok(AutoValue::Bool(value))
    }

    /// `Workbook.PrecisionAsDisplayed`: the file's `fullPrecision`, inverted.
    fn get_precision_as_displayed(&self, _: &ObjectRef, call: &Call<'_>) -> Reply {
        excel_no_args(call)?;
        let value = self.session_read(
            "Workbook.PrecisionAsDisplayed",
            |s| s.host().precision_as_displayed(),
            |n| n.precision_as_displayed,
        )?;
        Ok(AutoValue::Bool(value))
    }

    /// `Application.CalculationState`: xlDone (0) or xlPending (2); inside a worksheet function
    /// call the workbook is calculating, xlCalculating (1) (the documented constant).
    fn get_calculation_state(&self, _: &ObjectRef, call: &Call<'_>) -> Reply {
        excel_no_args(call)?;
        let state = self.session_read(
            "Application.CalculationState",
            |s| s.host().calculation_state(),
            |_| 1,
        )?;
        Ok(AutoValue::I4(state))
    }

    fn get_multithreaded(&self, _: &ObjectRef, call: &Call<'_>) -> Reply {
        excel_no_args(call)?;
        Ok(AutoValue::Object(object(
            "MultiThreadedCalculation",
            ObjectKey::MultiThreadedCalculation,
        )))
    }

    fn get_mtc_enabled(&self, _: &ObjectRef, call: &Call<'_>) -> Reply {
        excel_no_args(call)?;
        Ok(AutoValue::Bool(self.runtime().app.multithreaded.get().enabled))
    }

    fn put_mtc_enabled(&self, _: &ObjectRef, call: &Call<'_>) -> Reply {
        self.with_write(|_| {
            if call.args.len() != 1 {
                return Err(excel_error());
            }
            let enabled = geometry::boolean(call.arg(0))?;
            let held = &self.runtime().app.multithreaded;
            held.set(MultiThreaded { enabled, ..held.get() });
            Ok(AutoValue::Empty)
        })
    }

    /// xlThreadModeAutomatic (0) or xlThreadModeManual (1).
    fn get_mtc_mode(&self, _: &ObjectRef, call: &Call<'_>) -> Reply {
        excel_no_args(call)?;
        Ok(AutoValue::I4(i32::from(self.runtime().app.multithreaded.get().manual)))
    }

    fn put_mtc_mode(&self, _: &ObjectRef, call: &Call<'_>) -> Reply {
        self.with_write(|_| {
            if call.args.len() != 1 {
                return Err(excel_error());
            }
            let manual = match geometry::integer(call.arg(0)) {
                Ok(mode @ (0 | 1)) => mode == 1,
                _ => return Err(AutoError::excel(1004, "Unable to set the ThreadMode property of the MultiThreadedCalculation class")),
            };
            // Selecting either thread mode re-enables multithreaded calculation (ww36).
            let held = &self.runtime().app.multithreaded;
            held.set(MultiThreaded { enabled: true, manual, ..held.get() });
            Ok(AutoValue::Empty)
        })
    }

    /// Disabled calculation reports one thread. When enabled, automatic mode reports the processor
    /// count and manual mode reports the configured count.
    fn get_mtc_count(&self, _: &ObjectRef, call: &Call<'_>) -> Reply {
        excel_no_args(call)?;
        Ok(AutoValue::I4(self.runtime().app.multithreaded.get().thread_count()))
    }

    /// Setting a valid count selects manual thread mode (ww36).
    fn put_mtc_count(&self, _: &ObjectRef, call: &Call<'_>) -> Reply {
        self.with_write(|_| {
            if call.args.len() != 1 {
                return Err(excel_error());
            }
            let count = match geometry::integer(call.arg(0)) {
                Ok(count @ 1..=1024) => count as i32,
                Ok(_) => return Err(AutoError::Status(0x8007_0057_u32 as i32)),
                Err(_) => return Err(AutoError::excel(1004, "Unable to set the ThreadCount property of the MultiThreadedCalculation class")),
            };
            self.runtime().app.multithreaded.set(MultiThreaded { enabled: true, manual: true, count });
            Ok(AutoValue::Empty)
        })
    }

    /// `Application.Build`: the build number of the Excel version the application answers as, the newest known
    /// unless another is chosen (`Application.DnaCalcExcelVersion`).
    fn get_build(&self, _: &ObjectRef, call: &Call<'_>) -> Reply {
        excel_no_args(call)?;
        Ok(AutoValue::I4(self.runtime().excel_version().build() as i32))
    }

    /// `Application.Calculation`: xlCalculationAutomatic (-4105), xlCalculationManual (-4135) or
    /// xlCalculationSemiautomatic (2).
    fn get_calculation(&self, _: &ObjectRef, call: &Call<'_>) -> Reply {
        excel_no_args(call)?;
        let code = self.session_read(
            "Application.Calculation",
            |s| match s.calc_mode() {
                calc_doc::CalcMode::Manual => -4135,
                calc_doc::CalcMode::AutomaticExceptTables => 2,
                calc_doc::CalcMode::Automatic => -4105,
            },
            |n| n.calculation,
        )?;
        Ok(AutoValue::I4(code))
    }

    /// Setting a mode other than Manual recalculates, as Excel does on leaving manual mode.
    /// The mode is every open workbook's.
    fn put_calculation(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let mut set = None;
        let reply = self.mutate(target, call, |_, _| {
            if call.args.len() != 1 {
                return Err(AutoError::excel(
                    1004,
                    "Application-defined or object-defined error",
                ));
            }
            let mode = match geometry::integer(call.arg(0)) {
                Ok(-4105) => calc_doc::CalcMode::Automatic,
                // True too (Excel 16.0.20729).
                Ok(-4135 | -1) => calc_doc::CalcMode::Manual,
                Ok(2) => calc_doc::CalcMode::AutomaticExceptTables,
                _ => {
                    return Err(AutoError::excel(
                        1004,
                        "Unable to set the Calculation property of the Application class",
                    ));
                }
            };
            set = Some(mode);
            Ok(SessionCommand::SetCalcMode(mode))
        })?;
        if let (Some(mode), Ok(own)) = (set, self.metadata()) {
            self.runtime().calculate_beside(own.workbook, &crate::SkinIntent::SetCalcMode(mode), None);
        }
        Ok(reply)
    }

    fn get_caption(&self, _: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        let runtime = self.runtime();
        let caption = runtime.app.caption.borrow();
        Ok(caption.as_ref().map_or_else(
            || AutoValue::text("Microsoft Excel"),
            |caption| AutoValue::Text(caption.clone()),
        ))
    }

    fn put_caption(&self, _: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.len() != 1 {
            return Err(geometry::bad_count());
        }
        let caption = match call.arg(0) {
            AutoValue::Empty => None,
            AutoValue::Text(text) => Some(text.clone()),
            _ => return Err(geometry::type_mismatch()),
        };
        self.runtime().execute_app(self.actor(), AppCommand::SetCaption(caption))?;
        Ok(AutoValue::Empty)
    }

    fn get_reference_style(&self, _: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        Ok(AutoValue::I4(match self.runtime().app.reference_style.get() {
            geometry::ReferenceStyle::A1 => 1,
            geometry::ReferenceStyle::R1C1 => -4150,
        }))
    }

    fn put_reference_style(&self, _: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.len() != 1 {
            return Err(geometry::bad_count());
        }
        let style = match geometry::integer(call.arg(0)) {
            Ok(1) => geometry::ReferenceStyle::A1,
            Ok(-4150) => geometry::ReferenceStyle::R1C1,
            _ => {
                return Err(AutoError::excel(
                    1004,
                    "Unable to set the ReferenceStyle property of the Application class",
                ));
            }
        };
        self.runtime().execute_app(self.actor(), AppCommand::SetReferenceStyle(style))?;
        Ok(AutoValue::Empty)
    }

    fn get_cursor(&self, _: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        Ok(AutoValue::I4(self.runtime().mouse_pointer() as i32))
    }

    fn put_cursor(&self, _: &ObjectRef, call: &Call<'_>) -> Reply {
        use super::MousePointer;

        if call.args.len() != 1 {
            return Err(geometry::bad_count());
        }
        let pointer = match geometry::integer(call.arg(0))? {
            -4143 => MousePointer::Default,
            1 => MousePointer::Arrow,
            2 => MousePointer::Wait,
            3 => MousePointer::IBeam,
            _ => return Err(AutoError::excel(
                1004,
                "Unable to set the Cursor property of the Application class",
            )),
        };
        self.runtime().execute_app(self.actor(), AppCommand::SetMousePointer(pointer))?;
        Ok(AutoValue::Empty)
    }

    /// The text in the status bar, or False when Excel's own status shows.
    fn get_status_bar(&self, _: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        Ok(match &*self.runtime().app.status_bar.borrow() {
            Some(text) => AutoValue::text(text),
            None => AutoValue::Bool(false),
        })
    }

    /// Excel documents text assignment and Boolean False to restore its status.
    fn put_status_bar(&self, _: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.len() != 1 {
            return Err(geometry::bad_count());
        }
        let text = match call.arg(0) {
            // An empty text gives the bar back to the program, as False does (Excel's answers).
            AutoValue::Text(_) => call.arg(0).as_text().filter(|text| !text.is_empty()),
            AutoValue::Bool(false) | AutoValue::Empty | AutoValue::Null => None,
            AutoValue::Bool(true) => AutoValue::text("TRUE").as_text(),
            AutoValue::Date(date) => {
                let region = self.metadata()?.formats.profile
                    .unwrap_or_else(|| calc_func::locale::format_profile(calc_func::locale::LocaleId::EnUs));
                let code = region.short_date_pattern.to_ascii_lowercase();
                let shown = calc_func::cell_text(&region, calc_func::locale::DateSystem::System1900, &calc_value::CalcValue::number(*date), &code)
                    .map_err(|_| geometry::type_mismatch())?;
                AutoValue::text(&shown).as_text()
            }
            number @ (AutoValue::I2(_) | AutoValue::I4(_) | AutoValue::R4(_) | AutoValue::R8(_) | AutoValue::Currency(_)) => {
                AutoValue::text(&Self::entry_of(number)?).as_text()
            }
            _ => {
                return Err(AutoError::not_modelled(
                    "Application.StatusBar coercion",
                    "dc-oxh8w.9",
                ));
            }
        };
        self.runtime().execute_app(self.actor(), AppCommand::SetStatusBar(text))?;
        Ok(AutoValue::Empty)
    }

    fn get_screen_updating(&self, _: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        Ok(AutoValue::Bool(self.runtime().app.screen_updating.get()))
    }

    fn put_screen_updating(&self, _: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.len() != 1 {
            return Err(geometry::bad_count());
        }
        let enabled = geometry::boolean(call.arg(0))?;
        self.runtime().execute_app(self.actor(), AppCommand::SetScreenUpdating(enabled))?;
        Ok(AutoValue::Empty)
    }

    fn get_display_alerts(&self, _: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        Ok(AutoValue::Bool(self.runtime().app.display_alerts.get()))
    }

    fn put_display_alerts(&self, _: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.len() != 1 {
            return Err(geometry::bad_count());
        }
        let enabled = geometry::boolean(call.arg(0))?;
        self.runtime().execute_app(self.actor(), AppCommand::SetDisplayAlerts(enabled))?;
        Ok(AutoValue::Empty)
    }

    fn get_enable_cancel_key(&self, _: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        Ok(AutoValue::I4(self.runtime().app.cancel_key() as i32))
    }

    fn put_enable_cancel_key(&self, _: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.len() != 1 {
            return Err(geometry::bad_count());
        }
        let mismatch = || AutoError::excel(13, "Type mismatch");
        let number = match call.arg(0) {
            AutoValue::Empty | AutoValue::Bool(false) => 0.0,
            AutoValue::Bool(true) => -1.0,
            AutoValue::Null => return Err(AutoError::excel(94, "Invalid use of Null")),
            AutoValue::Date(value) => *value,
            AutoValue::Currency(value) => *value as f64 / 10_000.0,
            AutoValue::Text(value) => value
                .to_string_lossy()
                .trim()
                .parse()
                .map_err(|_| mismatch())?,
            value => super::report_draw::number(value).map_err(|_| mismatch())?,
        };
        let whole = number.round_ties_even();
        if !(f64::from(i32::MIN)..=f64::from(i32::MAX)).contains(&whole) {
            return Err(AutoError::excel(6, "Overflow"));
        }
        // Case 79 varied the prior setting. Non-enum Long values toggle between 0 and 1.
        let runtime = self.runtime();
        let setting = match whole as i32 {
            0 => CancelKey::Disabled,
            1 => CancelKey::Interrupt,
            2 => CancelKey::ErrorHandler,
            _ if matches!(runtime.app.cancel_key(), CancelKey::Disabled) => {
                CancelKey::Interrupt
            }
            _ => CancelKey::Disabled,
        };
        runtime.app.set_cancel_key(setting);
        Ok(AutoValue::Empty)
    }

    /// `Application.CutCopyMode`: 0 with nothing marked, also after a shape was copied, xlCopy (1) or xlCut (2) while the clipboard holds a
    /// Range.Copy or Range.Cut.
    fn get_cut_copy_mode(&self, _: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        Ok(match self.runtime().marked_copy() {
            None => AutoValue::I4(0),
            Some(mark) if mark.cut => AutoValue::I4(2),
            Some(_) => AutoValue::I4(1),
        })
    }

    /// Assigning False/0/0.0/Empty, True, xlCopy or xlCut cancels Cut or Copy mode and empties the clipboard's marked
    /// range (ww22).
    fn put_cut_copy_mode(&self, _: &ObjectRef, call: &Call<'_>) -> Reply {
        self.with_write(|_| {
            if call.args.len() != 1 {
                return Err(geometry::bad_count());
            }
            match call.arg(0) {
                AutoValue::Bool(false)
                | AutoValue::Empty
                | AutoValue::I2(0)
                | AutoValue::I4(0)
                | AutoValue::Currency(0) => self.runtime().execute_app(self.actor(), AppCommand::ClearMark)?,
                AutoValue::R4(v) if *v == 0.0 => self.runtime().execute_app(self.actor(), AppCommand::ClearMark)?,
                AutoValue::R8(v) if *v == 0.0 => self.runtime().execute_app(self.actor(), AppCommand::ClearMark)?,
                // ww22 (Excel 16.0.20625): True, 1, 2 (also as Double) clear a marked copy or cut and stay off from off.
                AutoValue::I2(1 | 2) | AutoValue::I4(1 | 2) | AutoValue::Bool(true) => {
                    self.runtime().execute_app(self.actor(), AppCommand::ClearMark)?
                }
                AutoValue::R4(v) if *v == 1.0 || *v == 2.0 => self.runtime().execute_app(self.actor(), AppCommand::ClearMark)?,
                AutoValue::R8(v) if *v == 1.0 || *v == 2.0 => self.runtime().execute_app(self.actor(), AppCommand::ClearMark)?,
                _ => return Err(excel_error()),
            }
            Ok(AutoValue::Empty)
        })
    }
}
