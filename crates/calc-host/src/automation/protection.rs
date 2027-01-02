//! Sheet protection a macro sets (dc-oxh8w.68): `Worksheet.Protect`, `Unprotect` and the `Protect*` getters, and the
//! refusal a macro meets when it writes a locked cell of a protected sheet. The state belongs to the Automation
//! profile; the file's own `sheetProtection` (a sheet that loaded protected) counts as contents-protected too.
use super::*;
use crate::sheet_protection::HeldProtection;
use calc_object_model::ReportItem;
use crate::{Allow, Editor, HostState, ProtectSheet, ProtectedEdit, ProtectionRefusal};

const OWNER: &str = "dc-9b7zd";
/// Protecting the workbook's structure.
const BOOK_OWNER: &str = "dc-x8cb5";

/// Whether the cells of style `style` are locked: the format's own flag, else its cell style's, else locked.
pub(crate) fn style_locked(host: &HostState, style: u32) -> bool {
    style_protection_flag(host, style, |protection| protection.locked).unwrap_or(true)
}

pub(crate) fn style_formula_hidden(host: &HostState, style: u32) -> bool {
    style_protection_flag(host, style, |protection| protection.hidden).unwrap_or(false)
}

fn style_protection_flag(
    host: &HostState,
    style: u32,
    flag: fn(&calc_doc_model::Protection) -> Option<bool>,
) -> Option<bool> {
    let styles = host.styles();
    let format = styles.cell_formats.get(style as usize);
    format
        .and_then(|f| f.protection.as_ref())
        .and_then(flag)
        .or_else(|| {
            format
                .and_then(|f| f.xf_id)
                .and_then(|id| styles.cell_style_formats.get(id as usize))
                .and_then(|f| f.protection.as_ref())
                .and_then(flag)
        })
}

pub(super) fn protected_sheet() -> AutoError {
    AutoError::excel(
        1004,
        "The cell or chart you're trying to change is on a protected sheet. To make a change, unprotect the sheet. You might be requested to enter a password.",
    )
}

/// Excel's 1004 for a command a protected sheet refuses outright (AutoFilter, SpecialCells, TextToColumns, Subtotal).
pub(super) fn protected_command() -> AutoError {
    AutoError::excel(
        1004,
        "You cannot use this command on a protected sheet. To use this command, you must first unprotect the sheet \
         (Review tab, Protect group, Unprotect Sheet button). You may be prompted for a password.",
    )
}

/// Excel's 1004 when protection refuses the property put `call`: "Unable to set the Bold property of the Font class";
/// Interior's members say "Application-defined or object-defined error" (Excel 16.0.20625, mvf1 protection matrix).
pub(super) fn property_refusal(call: &Call<'_>) -> AutoError {
    let class = calc_object_model::Descriptor::get().ty(call.interface).name.trim_start_matches('_');
    if class == "Interior" {
        return AutoError::excel(1004, "Application-defined or object-defined error");
    }
    match call.member.invoke {
        InvokeKind::Method => AutoError::excel(1004, format!("{} method of {class} class failed", call.member.name)),
        _ => AutoError::excel(1004, format!("Unable to set the {} property of the {class} class", call.member.name)),
    }
}

fn wrong_password() -> AutoError {
    AutoError::excel(
        1004,
        "The password you supplied is not correct. Verify that the CAPS LOCK key is off and be sure to use the correct capitalization.",
    )
}

pub(super) fn protection_refusal(refusal: ProtectionRefusal) -> AutoError {
    match refusal {
        ProtectionRefusal::WrongPassword => wrong_password(),
        ProtectionRefusal::PasswordNeeded => AutoError::not_modelled("The password prompt of a protected sheet or workbook", OWNER),
        ProtectionRefusal::Unknown(what) => AutoError::not_modelled(what, OWNER),
        ProtectionRefusal::NoSheet => protected_sheet(),
    }
}

/// `Unprotect` through `lift`: `given` is `None` for an omitted Password, and `Some(None)` for a number, which is never
/// the password (ww24 g/case4-5).
fn unprotect(
    given: Option<Option<&str>>,
    mut lift: impl FnMut(Option<&str>) -> Result<(), ProtectionRefusal>,
) -> Result<(), AutoError> {
    match (given, lift(given.flatten())) {
        (Some(None), Err(ProtectionRefusal::PasswordNeeded)) => Err(wrong_password()),
        (_, lifted) => lifted.map_err(protection_refusal),
    }
}

impl WorkbookAutomation {
    pub(super) fn register_protection(handlers: &mut Handlers<Self>) {
        handlers.on(
            "Worksheet",
            "Protect",
            InvokeKind::Method,
            Self::worksheet_protect,
        );
        handlers.on(
            "Worksheet",
            "Unprotect",
            InvokeKind::Method,
            Self::worksheet_unprotect,
        );
        handlers.on(
            "Worksheet",
            "ProtectContents",
            InvokeKind::Get,
            Self::protect_contents,
        );
        handlers.on(
            "Worksheet",
            "ProtectDrawingObjects",
            InvokeKind::Get,
            Self::protect_drawing_objects,
        );
        handlers.on(
            "Worksheet",
            "ProtectScenarios",
            InvokeKind::Get,
            Self::protect_scenarios,
        );
        handlers.on(
            "Worksheet",
            "ProtectionMode",
            InvokeKind::Get,
            Self::protection_mode,
        );
        handlers.on("Workbook", "Protect", InvokeKind::Method, Self::workbook_protect);
        handlers.on("Workbook", "Unprotect", InvokeKind::Method, Self::workbook_unprotect);
        handlers.on("Workbook", "ProtectStructure", InvokeKind::Get, Self::workbook_protect_structure);
    }

    /// What a macro may not do to the shapes and charts of a protected sheet (docs/plan/windows-evidence/mvf1 and
    /// calc-host-vba tests/fixtures/chart-sheets): it moves, colors, names, hides and shows them, but it adds and deletes
    /// none and changes no text, unless `UserInterfaceOnly` or `DrawingObjects:=False` was set. The settings of a chart
    /// stay as they are with `UserInterfaceOnly` too, all but its data and what `Format` gives, and a new chart is refused
    /// under any protection.
    pub(super) fn guard_objects(&self, target: &ObjectRef, call: &Call<'_>) -> Result<(), AutoError> {
        let ObjectKey::Report { sheet, ref item, .. } = target.key else { return Ok(()) };
        let page_member = |name: &str| crate::print_members::MEMBERS.contains(&name) || matches!(name, "Pages" | "Count" | "Parent" | "Creator" | "Application");
        if matches!(item, ReportItem::ChartPage(_)) && !page_member(&call.member.name) {
            return Err(AutoError::not_modelled(format!("{} of a chart on a worksheet", call.label()), "dc-3zb90"));
        }
        if call.member.invoke == InvokeKind::Get {
            return Ok(());
        }
        let label = call.label();
        let (class, member) = label.trim_start_matches('_').split_once('.').unwrap_or_default();
        let is = |words: &[&str]| words.contains(&class);
        let failed = |number, text: &str| Some(AutoError::excel(number, text));
        const RANGE: &str = "The specified value is out of range.";
        const FAILED: &str = "Application-defined or object-defined error";
        let framed = matches!(item, ReportItem::ChartObject(_) | ReportItem::ChartShape(_) | ReportItem::ChartShapes(_) | ReportItem::ChartPage(_));
        let of_a_chart = item.chart_part().is_some() && !framed;
        let new_chart = is(&["ChartObjects"]) && member == "Add" || is(&["Shapes"]) && !of_a_chart && member.starts_with("AddChart");
        // Whether it is refused under `UserInterfaceOnly` too.
        let mut always = false;
        let refusal = if new_chart {
            failed(1004, FAILED)
        } else if of_a_chart {
            always = true;
            let allowed = is(&["FillFormat", "LineFormat", "ColorFormat", "ChartFormat", "ShadowFormat", "GlowFormat", "SoftEdgeFormat", "ThreeDFormat"])
                || class.contains("2")
                || class == "Chart" && (matches!(member, "Name" | "Visible") || member.starts_with("Protect"));
            if call.member.invoke != InvokeKind::Method && !allowed {
                Some(AutoError::excel(-2147467259, format!("Method '{member}' of object '{}{class}' failed", if class == "Chart" { "_" } else { "" })))
            } else {
                None
            }
        } else if matches!(item, ReportItem::ChartShapes(_)) {
            None
        } else if is(&["Shapes", "Buttons", "CheckBoxes", "OptionButtons", "DropDowns", "ListBoxes", "Spinners", "ScrollBars", "GroupBoxes", "Labels", "Pictures", "TextBoxes", "DrawingObjects"])
            && ["Add", "Build", "Insert", "Paste"].iter().any(|word| member.starts_with(word))
        {
            if is(&["Shapes"]) { failed(1004, RANGE) } else { Some(AutoError::excel(1004, format!("{member} method of {class} class failed"))) }
        } else if member == "Duplicate" {
            always = true;
            failed(1004, RANGE)
        } else if member == "Caption" && is(&["Button", "CheckBox", "OptionButton", "Label", "GroupBox"]) {
            always = true;
            Some(AutoError::excel(1004, format!("Unable to set the Caption property of the {class} class")))
        } else if class == "Characters" && matches!(member, "Text" | "Caption") {
            Some(AutoError::excel(1004, format!("Unable to set the {member} property of the Characters class")))
        } else if ["Shape", "ShapeRange", "ChartObject", "ChartObjects", "Picture", "Button", "CheckBox", "OptionButton", "TextBox", "DropDown", "ListBox", "Label"].contains(&class)
            && matches!(member, "Delete" | "Cut")
            || class.starts_with("TextRange") && !matches!(member, "Select" | "Copy")
            || class == "TextBox" && matches!(member, "Text" | "Caption")
            || class == "ChartObject" && matches!(member, "Width" | "Height" | "Left" | "Top")
        {
            failed(-2147024809, RANGE)
        } else {
            None
        };
        let Some(refusal) = refusal else { return Ok(()) };
        let held = self.with_target(target, |access, _| {
            let session = Self::session_of(access, call)?;
            // A shape that isn't locked may go, a chart that isn't may go, move and grow, and a text that isn't may change
            // (Excel 16.0.20729).
            let of_text = matches!(member, "Text" | "Caption") || class.starts_with("TextRange") || class == "Characters";
            let open = match item {
                _ if of_text => Self::shape_id_of(target).and_then(|id| Self::shape_of(session, sheet, id)).is_ok_and(|shape| !shape.locks_text),
                ReportItem::Shape(id) if matches!(member, "Delete" | "Cut") => Self::shape_of(session, sheet, *id).is_ok_and(|shape| !shape.locked),
                ReportItem::ChartObject(part) | ReportItem::ChartShape(part) if member != "Duplicate" => {
                    session.host().model().definitions().charts(sheet).iter().any(|chart| chart.part == *part && !chart.locked)
                }
                _ => false,
            };
            if open {
                return Ok(AutoValue::Bool(false));
            }
            let held = session.host().held_protection(sheet);
            let program = held.as_ref().is_some_and(|held| held.objects && (always || !held.user_interface_only));
            Ok(AutoValue::Bool(program || new_chart && held.is_some()))
        })?;
        if matches!(held, AutoValue::Bool(true)) { Err(refusal) } else { Ok(()) }
    }

    /// Whether a macro may put new objects on the sheet by a way that names none: a paste, a slicer.
    pub(super) fn guard_drawing_objects(&self, session: &HostSession, sheet: SheetId) -> Result<(), AutoError> {
        if session.host().held_protection(sheet).is_some_and(|held| held.objects && !held.user_interface_only) {
            return Err(protected_sheet());
        }
        Ok(())
    }

    /// A macro's write to `reference`: refused with 1004 when a cell it covers is locked on a sheet protected for contents
    /// (unless `UserInterfaceOnly` was set).
    pub(super) fn guard_locked(
        &self,
        session: &HostSession,
        reference: &ReferenceLike,
    ) -> Result<(), AutoError> {
        for area in reference.areas() {
            self.guard_edit(session, area.sheet(), ProtectedEdit::Cells(std::slice::from_ref(area)))?;
        }
        Ok(())
    }

    /// A macro's `edit` of `sheet`: 1004 "protected sheet" when the sheet's protection refuses it to a program
    /// ([`HostState::protection_refuses_for`], the one rule for every protection gate, dc-l74t0).
    pub(super) fn guard_edit(&self, session: &HostSession, sheet: SheetId, edit: ProtectedEdit<'_>) -> Result<(), AutoError> {
        match session.host().protection_refuses_for(sheet, Editor::Program, edit) {
            Ok(false) => Ok(()),
            Ok(true) => Err(protected_sheet()),
            Err(reason) => Err(AutoError::not_modelled(reason, OWNER)),
        }
    }

    /// A macro's write to one area: [`Self::guard_locked`] for a [`GridArea`].
    pub(super) fn guard_area(
        &self,
        session: &HostSession,
        area: GridArea,
    ) -> Result<(), AutoError> {
        let reference =
            ReferenceLike::from_areas(vec![area]).map_err(|_| geometry::type_mismatch())?;
        self.guard_locked(session, &reference)
    }

    /// What a paste brings into the open cells of a protected sheet (Excel 16.0.20729): without AllowFormattingCells
    /// the contents alone, and nothing at all of formats, which is no error. `None` for nothing.
    pub(super) fn mode_under_protection(session: &HostSession, sheet: SheetId, mode: crate::PasteMode) -> Option<crate::PasteMode> {
        use crate::PasteMode::*;
        if !session.host().protection_refuses_for(sheet, Editor::Program, ProtectedEdit::Format).unwrap_or(true) {
            return Some(mode);
        }
        match mode {
            Formats => None,
            All | AllSpecial | AllExceptBorders | AllMergingConditionalFormats | FormulasAndNumberFormats => Some(Formulas),
            ValuesAndNumberFormats => Some(Values),
            other => Some(other),
        }
    }

    /// Whether protection holds for macros on `sheet`.
    pub(super) fn protects_from_macros(session: &HostSession, sheet: SheetId) -> bool {
        session.host().sheet_protection(sheet).is_some_and(|held| !held.user_interface_only)
    }

    /// The open cells of a protected sheet stay open whatever formats they are given.
    pub(super) fn keep_unlocked(&self, target: &ObjectRef, call: &Call<'_>, area: GridArea) -> Result<(), AutoError> {
        self.mutate(target, call, |_, _| {
            Ok(crate::SessionCommand::Command(crate::WorkbookCommand::FormatCells {
                areas: vec![area],
                patch: crate::FormatPatch { locked: Some(false), ..Default::default() },
            }))
        })
        .map(|_| ())
    }

    /// The area a copy or paste of `source` writes when given the destination `to`: a one-cell destination grows to the
    /// source's size (its height and width swapped when transposed), so its neighbours meet the protection too.
    pub(super) fn written_area(source: GridArea, to: GridArea, transpose: bool) -> GridArea {
        if to.cell_count() != 1 {
            return to;
        }
        let (height, width) = if transpose {
            (source.column_count(), source.row_count())
        } else {
            (source.row_count(), source.column_count())
        };
        CellKey::new(
            to.sheet(),
            to.first().row() + height - 1,
            to.first().column() + width - 1,
        )
        .ok()
        .and_then(|last| GridArea::new(to.first(), last).ok())
        .unwrap_or(to)
    }

    /// The protection of `sheet` when it is protected for contents.
    fn contents_protection(&self, session: &HostSession, sheet: SheetId) -> Option<HeldProtection> {
        session.host().held_protection(sheet)
            .filter(|held| held.contents)
    }

    /// Table features on a sheet protected for contents (ww22 protect/): `ListObjects.Add` is error 3000 and
    /// `ListObject.Delete` 1004, with `UserInterfaceOnly` too. `Unlist` is allowed.
    pub(super) fn guard_table_features(
        &self,
        session: &HostSession,
        sheet: SheetId,
        number: i32,
    ) -> Result<(), AutoError> {
        match self.contents_protection(session, sheet) {
            Some(_) => Err(AutoError::excel(
                number,
                "Table features aren't available because the sheet is protected.",
            )),
            None => Ok(()),
        }
    }

    /// `Worksheet.AutoFilterMode = False` on a sheet protected for contents: 1004 unless AllowFiltering (`UserInterfaceOnly`
    /// does not admit it).
    pub(super) fn guard_filter_mode(
        &self,
        session: &HostSession,
        sheet: SheetId,
    ) -> Result<(), AutoError> {
        match self.contents_protection(session, sheet) {
            Some(held) if !held.allow[Allow::Filtering as usize] => Err(AutoError::excel(
                1004,
                "Unable to set the AutoFilterMode property of the Worksheet class",
            )),
            _ => Ok(()),
        }
    }

    /// `Worksheet.ShowAllData` on a sheet protected for contents: 1004 unless `UserInterfaceOnly` (the Allow* flags do not
    /// admit it).
    pub(super) fn guard_show_all(
        &self,
        session: &HostSession,
        sheet: SheetId,
    ) -> Result<(), AutoError> {
        match self.contents_protection(session, sheet) {
            Some(held) if !held.user_interface_only => Err(AutoError::excel(
                1004,
                "Unable to get the ShowAllData property of the Worksheet class",
            )),
            _ => Ok(()),
        }
    }

    /// `Range.Insert` / `Range.Delete` of `area` on a protected sheet: [`ProtectedEdit::Shift`], refused with Excel's
    /// "Insert method of Range class failed" (mvf1 protection matrix, dc-irelq).
    pub(super) fn guard_shift(&self, session: &HostSession, area: GridArea, insert: bool) -> Result<(), AutoError> {
        let verb = if insert { "Insert" } else { "Delete" };
        self.guard_edit_as(session, area.sheet(), ProtectedEdit::Shift { area, insert }, || {
            AutoError::excel(1004, format!("{verb} method of Range class failed"))
        })
    }

    /// A macro's row height, column width or hidden state on a protected sheet: AllowFormattingRows (Columns), refused with
    /// Excel's "Unable to set the `property` property of the Range class" (mvf1 protection matrix, dc-irelq).
    pub(super) fn guard_dimension(
        &self,
        session: &HostSession,
        sheet: SheetId,
        rows: bool,
        property: &str,
    ) -> Result<(), AutoError> {
        let edit = if rows { ProtectedEdit::Rows } else { ProtectedEdit::Columns };
        self.guard_edit_as(session, sheet, edit, || {
            AutoError::excel(1004, format!("Unable to set the {property} property of the Range class"))
        })
    }

    /// A macro's `edit` of `sheet` refused with `refusal` when the sheet's protection refuses it to a program.
    pub(super) fn guard_edit_as(
        &self,
        session: &HostSession,
        sheet: SheetId,
        edit: ProtectedEdit<'_>,
        refusal: impl FnOnce() -> AutoError,
    ) -> Result<(), AutoError> {
        match session.host().protection_refuses_for(sheet, Editor::Program, edit) {
            Ok(false) => Ok(()),
            Ok(true) => Err(refusal()),
            Err(reason) => Err(AutoError::not_modelled(reason, OWNER)),
        }
    }

    /// A macro's change to the conditional formats: refused with 1004 while the sheet is protected for contents, with
    /// `UserInterfaceOnly` too, unless AllowFormattingCells was set (Excel 16.0.20729).
    pub(super) fn guard_conditional_rules(
        &self,
        session: &HostSession,
        sheet: SheetId,
    ) -> Result<(), AutoError> {
        match self.contents_protection(session, sheet) {
            Some(held) if !held.allow[Allow::FormattingCells as usize] => Err(AutoError::excel(1004, "Application-defined or object-defined error")),
            _ => Ok(()),
        }
    }

    fn worksheet_protect(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let sheet = Self::worksheet_sheet(target)?;
        if call.args.len() > 16 {
            return Err(geometry::bad_count());
        }
        let password = Self::new_password(call.arg(0))?;
        let ObjectKey::Worksheet { workbook, .. } = target.key else { return Err(geometry::type_mismatch()) };
        let runtime = self.runtime();
        let was_person_only = runtime.app.person_only.borrow().contains(&(workbook, sheet));
        let flag = |index: usize, default: bool| geometry::flag(call.arg(index), default);
        let protect = ProtectSheet {
            password,
            objects: flag(1, true)?,
            contents: flag(2, true)?,
            scenarios: flag(3, true)?,
            // Where it is left out, it stays as the sheet's last protection had it, also after an Unprotect.
            user_interface_only: flag(4, was_person_only)?,
            allow: {
                let mut allow = [false; 11];
                for (offset, slot) in allow.iter_mut().enumerate() {
                    *slot = flag(5 + offset, false)?;
                }
                allow
            },
            no_select: [false; 2],
        };
        let missing = call.arg(0).is_missing();
        self.with_write(|session| {
            let meta = self.metadata()?;
            self.validate(target, &meta)?;
            match session.host().held_protection(sheet) {
                Some(held) if !held.password.is_empty() => {
                    if missing {
                        return Err(protection_refusal(ProtectionRefusal::PasswordNeeded));
                    }
                    match session.protect_sheet(sheet, &protect) {
                        // With another password the sheet stays protected as it is, by its first password (Excel 16.0.20729).
                        Err(ProtectionRefusal::WrongPassword) if call.arg(4).is_missing() => return Ok(AutoValue::Empty),
                        protected => protected.map_err(protection_refusal)?,
                    }
                }
                // Protecting a sheet that is already protected without a password leaves its protection as it is, but
                // not where UserInterfaceOnly is said (Excel's answers in fixtures/filters-and-sheets).
                Some(held) if !call.arg(4).is_missing() => {
                    let same = protect.password.is_none()
                        && (protect.objects, protect.contents, protect.scenarios, protect.allow) == (held.objects, held.contents, held.scenarios, held.allow);
                    if !same || !protect.user_interface_only && held.user_interface_only {
                        let protect = ProtectSheet { no_select: held.no_select, ..protect.clone() };
                        session.protect_sheet(sheet, &protect).map_err(protection_refusal)?;
                    } else if protect.user_interface_only {
                        // Workbook_Open procedures protect every sheet of the file so again, because no file keeps this.
                        session.open_to_programs(sheet);
                    }
                }
                Some(_) => return Ok(AutoValue::Empty),
                None => session.protect_sheet(sheet, &protect).map_err(protection_refusal)?,
            }
            let mut person_only = runtime.app.person_only.borrow_mut();
            if protect.user_interface_only {
                person_only.insert((workbook, sheet));
            } else {
                person_only.remove(&(workbook, sheet));
            }
            Ok(AutoValue::Empty)
        })
    }

    /// The Password a `Protect` sets.
    fn new_password(value: &AutoValue) -> Result<Option<String>, AutoError> {
        Ok(match value {
            AutoValue::Missing | AutoValue::Empty => None,
            AutoValue::Text(t) => Some(t.to_string_lossy()).filter(|p| !p.is_empty()),
            // ww21 Protect.numericPassword: an integer is accepted as its decimal text.
            AutoValue::I2(n) => Some(n.to_string()),
            AutoValue::I4(n) => Some(n.to_string()),
            // ww24 g/case5: a double is the text Excel shows for it (1.5 needs "1.5").
            AutoValue::R8(n) => Some(Self::number_password(*n)?),
            AutoValue::R4(n) => Some(Self::number_password(f64::from(*n))?),
            _ => return Err(geometry::type_mismatch()),
        })
    }

    /// The Password an `Unprotect` gives, as [`unprotect`] takes it.
    fn given_password(value: &AutoValue) -> Result<Option<Option<String>>, AutoError> {
        Ok(match value {
            AutoValue::Missing => None,
            AutoValue::Empty => Some(Some(String::new())),
            AutoValue::Text(t) => Some(Some(t.to_string_lossy())),
            // ww24 g/case4-5: a number is never the password, even when its text is (1004).
            AutoValue::I2(_) | AutoValue::I4(_) | AutoValue::R4(_) | AutoValue::R8(_) => Some(None),
            _ => return Err(geometry::type_mismatch()),
        })
    }

    fn workbook_protect(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.len() > 3 {
            return Err(geometry::bad_count());
        }
        let password = Self::new_password(call.arg(0))?;
        let flag = |index: usize| match call.arg(index) {
            AutoValue::Missing | AutoValue::Empty => Ok(None),
            value => geometry::boolean(value).map(Some),
        };
        // Windows is read and does nothing, as in Excel.
        let (structure, _) = (flag(1)?, flag(2)?);
        self.with_write(|session| {
            let meta = self.metadata()?;
            self.validate(target, &meta)?;
            session.protect_workbook(password.as_deref(), structure).map_err(protection_refusal)?;
            Ok(AutoValue::Empty)
        })
    }

    fn workbook_unprotect(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.len() > 1 {
            return Err(geometry::bad_count());
        }
        // Unlike a sheet's, a book's password may be given as a number.
        let given = match call.arg(0) {
            AutoValue::Missing => None,
            other => Some(Some(Self::new_password(other)?.unwrap_or_default())),
        };
        self.with_write(|session| {
            let meta = self.metadata()?;
            self.validate(target, &meta)?;
            unprotect(given.as_ref().map(Option::as_deref), |password| session.unprotect_workbook(password))?;
            Ok(AutoValue::Empty)
        })
    }

    fn workbook_protect_structure(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.with_target(target, |access, _| {
            no_args(call)?;
            let Access::Session(session, _) = access else {
                return Err(AutoError::not_modelled(call.label(), BOOK_OWNER));
            };
            Ok(AutoValue::Bool(session.host().structure_protected()))
        })
    }

    /// The text a numeric `Password` stands for: plain decimal for the magnitudes Excel prints without an exponent.
    fn number_password(n: f64) -> Result<String, AutoError> {
        if n.is_finite() && (n == 0.0 || (1e-5..1e15).contains(&n.abs())) {
            Ok(format!("{n}"))
        } else {
            Err(AutoError::not_modelled(
                "Worksheet.Protect with a Password number Excel prints in exponent form",
                OWNER,
            ))
        }
    }

    fn worksheet_unprotect(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let sheet = Self::worksheet_sheet(target)?;
        if call.args.len() > 1 {
            return Err(geometry::bad_count());
        }
        let given = Self::given_password(call.arg(0))?;
        self.with_write(|session| {
            let meta = self.metadata()?;
            self.validate(target, &meta)?;
            // ww21 Unprotect.omitted: Excel opens the Unprotect Sheet dialog.
            unprotect(given.as_ref().map(Option::as_deref), |password| session.unprotect_sheet(sheet, password))?;
            Ok(AutoValue::Empty)
        })
    }

    fn protection_flag(
        &self,
        target: &ObjectRef,
        call: &Call<'_>,
        read: fn(&HeldProtection) -> bool,
    ) -> Reply {
        no_args(call)?;
        let sheet = Self::worksheet_sheet(target)?;
        self.with_write(|session| {
            let meta = self.metadata()?;
            self.validate(target, &meta)?;
            Ok(AutoValue::Bool(
                session.host().held_protection(sheet)
                    .is_some_and(|held| read(&held)),
            ))
        })
    }
    fn protect_contents(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.protection_flag(target, call, |p| p.contents)
    }
    fn protect_drawing_objects(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.protection_flag(target, call, |p| p.objects)
    }
    fn protect_scenarios(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.protection_flag(target, call, |p| p.scenarios)
    }
    fn protection_mode(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.protection_flag(target, call, |p| p.user_interface_only)
    }
}
