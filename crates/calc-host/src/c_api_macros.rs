//! What a command of a C API add-in does to a workbook: Excel's own commands (`xlc...`), and the workbook of a
//! host without COM, where the add-in was rebuilt for Linux or for a page (dc-4oxcr).

use crate::automation::WorkbookAutomation;
use calc_object_model::addin_calls::AddinObjects;
use calc_value::{CalcArray, CalcValue, EXCEL_TEXT_MAX_UTF16_CODE_UNITS, ExcelText, ReferenceLike, SheetId};
pub use calc_xll_values::{MacroWorkbook, RibbonText};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

/// What a command asked of one of its add-in's panes.
#[derive(Clone, Debug, PartialEq)]
pub struct PaneRequest {
    pub name: String,
    pub title: String,
    /// The form as JSON text, or what xlcall.h names beside it. Without one the pane closes.
    pub form: Option<String>,
    /// The command to run after each thing the person does.
    pub command: String,
    /// The last thing the person did that the add-in knew of when it made the form.
    pub seen: u64,
}

#[derive(Default)]
struct Told {
    waiting: std::collections::VecDeque<(u64, String)>,
    seen: u64,
}

/// The panes of one add-in between its commands and the page: what the person did, until a command takes it, and
/// what the commands ask for, until their run has ended.
#[derive(Default)]
pub struct AddinPanes {
    told: RefCell<BTreeMap<String, Told>>,
    asked: RefCell<Vec<PaneRequest>>,
}

impl AddinPanes {
    /// Keep what the person did in the pane `name`, which is the pane's thing number `number`.
    pub fn tell(&self, name: &str, number: u64, event: String) {
        self.told.borrow_mut().entry(name.into()).or_default().waiting.push_back((number, event));
    }

    /// The page's numbers begin again, as they do when the person loads it again.
    pub fn restart(&self, name: &str) {
        self.told.borrow_mut().remove(name);
    }

    /// The next thing the person did in the pane `name`, as a command of the add-in hears it.
    pub fn next_event(&self, name: &str) -> Option<String> {
        let mut told = self.told.borrow_mut();
        let told = told.get_mut(name)?;
        let (number, event) = told.waiting.pop_front()?;
        told.seen = number;
        Some(event)
    }

    /// Ask as a command of the add-in does.
    pub fn ask(&self, request: PaneRequest) {
        self.asked.borrow_mut().push(request);
    }

    pub fn take_requests(&self) -> Vec<PaneRequest> {
        self.asked.take()
    }

    fn call(&self, operands: &[CalcValue]) -> Result<CalcValue, (i32, String)> {
        use calc_xll_values::{INVALID_COUNT, INVALID_OPER};
        let text = |at: usize| {
            operands[at].as_text().map(|text| text.to_string_lossy()).ok_or_else(|| (INVALID_OPER, "xlDnaPane takes texts".to_owned()))
        };
        if !matches!(operands.len(), 1 | 4) {
            return Err((INVALID_COUNT, "xlDnaPane expects one or four arguments".into()));
        }
        let name = text(0)?;
        let mut told = self.told.borrow_mut();
        let told = told.entry(name.clone()).or_default();
        if operands.len() == 1 {
            let event = told.waiting.pop_front().map(|(number, event)| {
                told.seen = number;
                event
            });
            return Ok(told_text(&event.unwrap_or_default()));
        }
        let form = match operands[2].as_array() {
            // A form can be longer than the longest text.
            Some(pieces) => {
                let pieces = pieces.iter_row_major().filter_map(|piece| piece.as_text());
                String::from_utf16_lossy(&pieces.flat_map(|piece| piece.utf16_code_units()).copied().collect::<Vec<_>>())
            }
            None => text(2)?,
        };
        let form = Some(form).filter(|form| !form.is_empty());
        let request = PaneRequest { name, title: text(1)?, form, command: text(3)?, seen: told.seen };
        self.asked.borrow_mut().push(request);
        Ok(CalcValue::logical(true))
    }
}

/// An event as a text, or as a column of pieces where it is longer than the longest text.
fn told_text(event: &str) -> CalcValue {
    let units: Vec<u16> = event.encode_utf16().collect();
    let mut pieces = units.chunks(EXCEL_TEXT_MAX_UTF16_CODE_UNITS);
    let text = |units: &[u16]| CalcValue::text(ExcelText::from_utf16_code_units(units.to_vec()));
    if pieces.len() < 2 {
        return text(pieces.next().unwrap_or_default());
    }
    CalcValue::array(CalcArray::from_rows(pieces.map(|piece| vec![text(piece)]).collect()).expect("each row has one cell"))
}

/// One workbook as the commands of rebuilt add-ins see it. The caller lends the model its session
/// ([`WorkbookAutomation::with_event_session`]) around each command.
pub struct AddinWorkbook {
    model: Rc<WorkbookAutomation>,
    objects: Rc<AddinObjects>,
    /// `None` where the commands of several add-ins run at once.
    panes: Option<Rc<AddinPanes>>,
}

impl AddinWorkbook {
    /// `objects` are the program's own, since an add-in can keep an object from one command to the next.
    pub fn new(model: Rc<WorkbookAutomation>, objects: Rc<AddinObjects>, panes: Option<Rc<AddinPanes>>) -> Self {
        Self { model, objects, panes }
    }

    /// `ALERT` (message_text, type_num, help_ref): 1 asks with OK and Cancel, 2 informs and 3 warns. FALSE says Cancel.
    /// From Microsoft's reference: Excel's own box waits for a person, so its answers were not asked for (dc-17spk.17).
    fn alert(&self, operands: &[CalcValue]) -> Result<CalcValue, (i32, String)> {
        use calc_xll_values::{FAILED, INVALID_COUNT, INVALID_FUNCTION, INVALID_OPER};
        let (text, kind) = match operands {
            [text] => (text, None),
            [text, kind] => (text, Some(kind).filter(|kind| !kind.is_missing())),
            [_, _, _] => return Err((INVALID_FUNCTION, "dc-17spk.17: ALERT with a help topic is not modelled".into())),
            _ => return Err((INVALID_COUNT, "ALERT takes one to three operands".into())),
        };
        let text = match (text.as_text(), text.as_number()) {
            (Some(text), _) => text.to_string_lossy(),
            (_, Some(number)) => number.to_string(),
            _ => return Err((INVALID_OPER, "ALERT shows a text".into())),
        };
        // MsgBox's numbers: OK and Cancel with a question mark, and the marks for information and a warning.
        let buttons = match kind.map_or(Some(2.0), CalcValue::as_number) {
            Some(1.0) => 1 + 32,
            Some(2.0) => 64,
            Some(3.0) => 48,
            _ => return Err((FAILED, "ALERT knows the types 1, 2 and 3".into())),
        };
        let pressed = self.objects.message(&text, "DNA Calc", buttons)
            .ok_or_else(|| (INVALID_FUNCTION, "dc-17spk.17: ALERT needs a program with a window".to_owned()))?;
        Ok(CalcValue::logical(pressed == 1))
    }
}

impl MacroWorkbook for AddinWorkbook {
    fn active_sheet(&self) -> Option<SheetId> {
        self.model.macro_sheet()
    }
    fn sheet_name(&self, sheet: SheetId) -> Result<String, String> {
        self.model.sheet_with_book(sheet).map_err(|why| why.description())
    }
    fn sheet_named(&self, name: &str) -> Option<SheetId> {
        self.model.sheet_by_text(name)
    }
    fn read(&self, reference: &ReferenceLike) -> Result<CalcValue, String> {
        self.model.xl_coerce(reference).map_err(|why| why.description())
    }
    fn set(&self, destination: &ReferenceLike, value: Option<&CalcValue>) -> Result<(), String> {
        self.model.xl_set(destination, value).map_err(|why| why.description())
    }
    fn command(&self, function: i32, operands: &[CalcValue]) -> Result<Option<CalcValue>, (i32, String)> {
        if function == calc_xll_values::XL_COMMAND | 118 {
            return self.alert(operands).map(Some);
        }
        workbook_xlc(self.model.as_ref(), function, operands)
    }
    fn look(&self, function: i32, operands: &[CalcValue]) -> Result<CalcValue, (i32, String)> {
        use calc_xll_values::{FAILED, INVALID_COUNT, XLF_SELECTION, is_information};
        let failed = |why: calc_object_model::AutoError| (FAILED, why.description());
        if is_information(function) {
            return self.model.xl_information(function, operands).map_err(failed)?;
        }
        if !operands.is_empty() {
            return Err((INVALID_COUNT, "ACTIVE.CELL and SELECTION take no arguments".into()));
        }
        if self.model.xl_chart_is_active().map_err(failed)? {
            // Excel answers the word for the selection, and for the active cell that of the worksheet that was last in front.
            return match function {
                XLF_SELECTION => Ok(CalcValue::text(calc_value::ExcelText::from_interop_assignment("Chart"))),
                _ => Err((FAILED, "dc-9x1fr: ACTIVE.CELL while a chart sheet is active is not modelled".into())),
            };
        }
        self.model.xl_selected(function == XLF_SELECTION).map(CalcValue::reference).map_err(failed)
    }
    fn object(&self, operands: &[CalcValue]) -> CalcValue {
        self.objects.call(self.model.as_ref(), operands)
    }
    fn pane(&self, operands: &[CalcValue]) -> Result<CalcValue, (i32, String)> {
        self.panes.as_ref().ok_or_else(calc_xll_values::no_panes)?.call(operands)
    }
}

/// Run one of Excel's own commands on the workbook of `model`. An add-in names cells by references; a command that takes a
/// value there gets what the cells hold.
pub fn workbook_xlc(model: &WorkbookAutomation, function: i32, operands: &[CalcValue]) -> Result<Option<CalcValue>, (i32, String)> {
    use crate::c_api_commands::{command_for_callback, reference_operands};
    use calc_xll_values::{INVALID_OPER, XL_INTL, XL_PROMPT};
    let command = command_for_callback((function & !(XL_INTL | XL_PROMPT)) as u32);
    let places = command.map_or(&[][..], reference_operands);
    let failed = |why: calc_object_model::AutoError| (INVALID_OPER, why.description());
    let operands = operands.iter().enumerate().map(|(place, operand)| {
        let Some(reference) = operand.as_reference() else { return Ok(operand.clone()) };
        if !places.contains(&place) {
            return model.xl_coerce(reference).map_err(failed);
        }
        let [area] = reference.areas() else {
            return Err((INVALID_OPER, "dc-17spk.17: a command on several areas at once is not modelled".into()));
        };
        let corner = |at: calc_value::CellKey| format!("R{}C{}", at.row(), at.column());
        let sheet = model.xl_sheet_name(area.sheet()).map_err(failed)?.replace('\'', "''");
        let name = format!("'{sheet}'!{}:{}", corner(area.first()), corner(area.last()));
        let mut name = if area.cell_count() == 1 { name[..name.rfind(':').unwrap_or(name.len())].to_owned() } else { name };
        // A name is given what it refers to as a formula; a text without the sign would be a constant.
        if command.is_some_and(|command| command.xlm == "DEFINE.NAME") {
            name.insert(0, '=');
        }
        Ok(CalcValue::text(ExcelText::from_interop_assignment(&name)))
    }).collect::<Result<Vec<_>, _>>()?;
    measured_xlc(model, function, &operands)
}

/// Run one of Excel's own commands, in the forms that Excel was asked about.
pub fn measured_xlc(
    model: &dyn calc_object_model::ObjectModel,
    function: i32,
    operands: &[CalcValue],
) -> Result<Option<CalcValue>, (i32, String)> {
    use crate::c_api_commands::{XlcError, command_for_callback, execute};
    use calc_object_model::{
        AutoValue,
        profile::worksheet_function::{from_calc, to_calc},
    };
    use calc_xll_values::{FAILED, INVALID_COUNT, INVALID_FUNCTION, INVALID_OPER, XL_INTL, XL_PROMPT};

    let unsupported = || {
        (
            INVALID_FUNCTION,
            "dc-17spk.17: C2 command is not modelled".into(),
        )
    };
    let flags = function & (XL_INTL | XL_PROMPT);
    let command = command_for_callback((function & !flags) as u32).ok_or_else(unsupported)?;
    // ww17 C2, ww36 xlc9 and tests/fixtures/information/commands.tsv observed these forms from registered macros.
    match (command.xlm, flags, operands) {
        (
            "CALCULATE.DOCUMENT" | "CALCULATE.NOW" | "CANCEL.COPY" | "CLEAR" | "COLUMN.WIDTH" | "COPY" | "CUT" | "DEFINE.NAME"
            | "DELETE.NAME" | "ECHO" | "EDIT.DELETE" | "FORMAT.NUMBER" | "FORMULA" | "FORMULA.ARRAY" | "FORMULA.GOTO"
            | "INSERT" | "OPTIONS.CALCULATION" | "PASTE" | "PASTE.SPECIAL" | "ROW.HEIGHT" | "SELECT" | "SELECT.SPECIAL"
            | "WORKBOOK.ACTIVATE" | "WORKBOOK.INSERT" | "WORKBOOK.NAME" | "WORKBOOK.SELECT",
            0,
            _,
        ) => {}
        ("CLEAR", _, [] | [_]) => {}
        ("FORMULA", _, [formula, target])
            if formula.as_text().is_some() && target.as_text().is_some() => {}
        ("SELECT", _, [target]) if target.as_text().is_some() => {}
        ("ECHO", XL_PROMPT, [operand]) if operand.as_logical() == Some(true) => {}
        ("RUN", 0, [name, step])
            if name.as_text().is_some()
                && step.as_number().is_some_and(|step| !matches!(step, 0.0 | 1.0)) => {}
        _ => return Err(unsupported()),
    }
    if operands.len() > command.max_operands {
        return Err((
            INVALID_COUNT,
            format!("Too many operands for {}", command.xlm),
        ));
    }
    if command.xlm == "ECHO"
        && matches!(operands, [value] if !value.is_missing() && value.as_logical().is_none() && value.as_number().is_none())
    {
        return Err((
            INVALID_OPER,
            "ECHO takes a Boolean or numeric operand".into(),
        ));
    }
    let args = operands
        .iter()
        .map(from_calc)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| (INVALID_OPER, error.description()))?;
    match execute(model, command.ordinal, &args) {
        Ok(AutoValue::Bool(value)) => Ok(Some(CalcValue::logical(value))),
        Ok(value @ AutoValue::Error(_)) if command.xlm == "RUN" => to_calc(&value)
            .map(Some)
            .map_err(|error| (FAILED, error.description())),
        Ok(_) => Err((FAILED, format!("{} did not return a Boolean", command.xlm))),
        Err(XlcError::Operand(message)) => Err((INVALID_OPER, message.into())),
        Err(XlcError::Model(error)) => Err((FAILED, error.description())),
        Err(XlcError::NotModelled { what, owner }) => {
            Err((INVALID_FUNCTION, format!("{owner}: {what}")))
        }
        Err(XlcError::NotServed(_)) => Err(unsupported()),
    }
}

#[cfg(test)]
mod tests {
    use super::measured_xlc;
    use crate::{
        HostOptions, HostSession, MemorySource, OpenPolicy, SkinIntent,
        automation::{AutomationHost, WorkbookAutomation},
    };
    use calc_object_model::{AutoError, AutoValue, Call, Descriptor, InvokeKind, ObjectModel};
    use calc_value::{CalcValue, CellKey, ExcelText, WorksheetErrorCode};
    use calc_xll_values::{XL_COMMAND, XL_INTL, XL_PROMPT};
    use std::{
        cell::{Cell, RefCell},
        rc::Rc,
        sync::Arc,
    };

    struct Host {
        session: RefCell<HostSession>,
        events: Cell<bool>,
    }

    impl calc_object_model::profile::ApplicationHost for Host {
        fn hwnd(&self) -> isize {
            0
        }

        fn run(&self, _: &str, _: &[AutoValue]) -> Result<AutoValue, AutoError> {
            Err(AutoError::not_modelled("Run in C2 replay", "dc-17spk.17"))
        }

        fn events_enabled(&self) -> bool {
            self.events.get()
        }

        fn set_events_enabled(&self, enabled: bool) {
            self.events.set(enabled);
        }
    }

    impl AutomationHost for Host {
        fn with_invocation(
            &self,
            _: &mut dyn FnMut(
                &mut dyn calc_func::UserFunctionContext,
            ) -> Result<AutoValue, AutoError>,
        ) -> Option<Result<AutoValue, AutoError>> {
            None
        }

        fn with_session(
            &self,
            call: &mut dyn FnMut(&HostSession) -> Result<AutoValue, AutoError>,
        ) -> Result<AutoValue, AutoError> {
            call(&self.session.borrow())
        }

        fn with_session_mut(
            &self,
            call: &mut dyn FnMut(&mut HostSession) -> Result<AutoValue, AutoError>,
        ) -> Result<AutoValue, AutoError> {
            call(&mut self.session.borrow_mut())
        }
    }

    /// Native-only: replays the measured workbook command handler used by the XLL host.
    #[test]
    fn c2_workbook_command_replay() {
        let mut session = HostSession::open(
            Arc::new(MemorySource::new(
                include_bytes!("../tests/fixtures/dc_09v/formats.xlsx")
                    .to_vec(),
            )),
            &OpenPolicy::default(),
            HostOptions {
                calc_mode: Some(crate::CalcMode::Automatic),
                ..Default::default()
            },
        )
        .unwrap();
        let sheet = session.host().sheets()[0].id();
        for (row, column, value) in [(1, 1, "11"), (1, 5, "5"), (2, 2, "22")] {
            let at = CellKey::new(sheet, row, column).unwrap();
            assert!(
                session
                    .dispatch(SkinIntent::EnterCell {
                        at,
                        text: value.into()
                    })
                    .accepted()
            );
        }
        let host = Rc::new(Host {
            session: RefCell::new(session),
            events: Cell::new(true),
        });
        let model = WorkbookAutomation::new(host.clone());
        model.context_changed(&host.session.borrow());
        let text = |text: &str| CalcValue::text(ExcelText::from_interop_assignment(text));
        let formula = || vec![text("=RC[-1]+1"), text("R1C6")];
        let cases = [
            (96, vec![text("=RC[-1]*2"), text("R1C2:R2C2")]),
            (96 | XL_INTL, formula()),
            (96 | XL_PROMPT, formula()),
            (96 | XL_INTL | XL_PROMPT, formula()),
            (167, vec![]),
            (109 | XL_INTL, vec![text("R3C3")]),
            (109, vec![text("R2C2")]),
        ];
        let results: Vec<_> = cases
            .iter()
            .map(|(command, args)| measured_xlc(&model, XL_COMMAND | command, args))
            .collect();
        assert_eq!(
            results,
            vec![Ok(Some(CalcValue::logical(true))); cases.len()]
        );

        let app = model.application();
        let get = |target: &calc_object_model::ObjectRef, name, args| {
            model
                .invoke(
                    target,
                    &Call {
                        interface: target.interface,
                        member: Descriptor::get()
                            .member(target.interface, name, InvokeKind::Get)
                            .unwrap(),
                        args,
                        lcid: 0,
                    },
                )
                .unwrap()
        };
        let read = |address| {
            let AutoValue::Object(range) = get(&app, "Range", vec![AutoValue::text(address)])
            else {
                panic!("Range({address}) did not return a range");
            };
            let value = get(&range, "Value2", vec![]);
            model.released(&range);
            value
        };
        assert!(matches!(read("B1"), AutoValue::R8(22.0)));
        assert!(matches!(read("B2"), AutoValue::R8(22.0)));
        assert!(matches!(read("F1"), AutoValue::R8(6.0)));

        // Replay the ww17 cell shifts and omitted CLEAR, and
        // the two ww36 worksheet-insertion forms against the same active workbook.
        let run = |command, args: &[CalcValue]| measured_xlc(&model, XL_COMMAND | command, args);
        let select_b2 = || {
            assert_eq!(
                run(109, &[text("R2C2")]),
                Ok(Some(CalcValue::logical(true)))
            );
        };
        let shift = [CalcValue::number(1.0)];
        let inserted = run(55, &shift);
        let after_insert = read("C2");
        select_b2();
        let deleted = run(54, &shift);
        let after_delete = read("B2");
        select_b2();
        let cleared = run(52, &[]);
        let after_clear = read("B2");

        let sheet_count = || host.session.borrow().host().sheets().len();
        let initial_sheets = sheet_count();
        let typed_sheet = run(354, &[CalcValue::number(1.0)]);
        let default_sheet = run(354, &[]);
        let replies = [inserted, deleted, cleared, typed_sheet, default_sheet];
        assert_eq!(replies, [(); 5].map(|_| Ok(Some(CalcValue::logical(true)))));
        assert!(matches!(after_insert, AutoValue::R8(22.0)));
        assert!(matches!(after_delete, AutoValue::R8(22.0)));
        assert!(matches!(after_clear, AutoValue::Empty));
        assert_eq!(sheet_count(), initial_sheets + 2);

        // ww18 recorded a successful callback carrying #VALUE! and no macro invocation.
        assert_eq!(
            run(17, &[text("Ww18RunArg"), CalcValue::number(601.0)]),
            Ok(Some(CalcValue::error(WorksheetErrorCode::Value)))
        );

        // ww36 xlc9: CLEAR with XL_INTL succeeds; cross-sheet and 3-D SELECT return xlretFailed.
        select_b2();
        let AutoValue::Object(b2) = get(&app, "Range", vec![AutoValue::text("B2")]) else {
            panic!("Range(B2) did not return a range");
        };
        model
            .invoke(
                &b2,
                &Call {
                    interface: b2.interface,
                    member: Descriptor::get()
                        .member(b2.interface, "Value2", InvokeKind::Put)
                        .unwrap(),
                    args: vec![AutoValue::R8(99.0)],
                    lcid: 0,
                },
            )
            .unwrap();
        model.released(&b2);
        assert_eq!(
            run(52 | XL_INTL, &[CalcValue::number(3.0)]),
            Ok(Some(CalcValue::logical(true)))
        );
        assert!(matches!(read("B2"), AutoValue::Empty));
        let other_name = host.session.borrow().host().sheets()[1]
            .name()
            .text()
            .to_string_lossy();
        let active_name = host.session.borrow().host().sheets()[0]
            .name()
            .text()
            .to_string_lossy();
        for bad_select in [
            format!("{other_name}!R1C1"),
            format!("{active_name}:{other_name}!R1C1"),
        ] {
            assert_eq!(
                run(109, &[text(&bad_select)]).unwrap_err().0,
                calc_xll_values::FAILED,
                "{bad_select}"
            );
        }
    }
}
