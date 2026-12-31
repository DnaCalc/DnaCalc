//! What a command of a C API add-in does to a workbook: Excel's own commands (`xlc...`), and the workbook of a
//! host without COM, where the add-in was rebuilt for Linux or for a page (dc-4oxcr).

use crate::automation::WorkbookAutomation;
pub use crate::c_api_dialog::{DialogScreen, DialogStep, ShowDialog};
use calc_object_model::addin_calls::AddinObjects;
use calc_value::{CalcArray, CalcValue, CellKey, EXCEL_TEXT_MAX_UTF16_CODE_UNITS, ExcelText, GridArea, ReferenceLike, SheetId};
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

/// One workbook as the commands of rebuilt add-ins see it, and the one that a command makes or brings to the front
/// (`xlcNew`). The caller lends the model its session ([`WorkbookAutomation::with_event_session`]) around each command.
pub struct AddinWorkbook {
    model: Rc<WorkbookAutomation>,
    /// The active workbook when the command began. `model` is in front until another comes there.
    began: Option<u64>,
    objects: Rc<AddinObjects>,
    /// `None` where the commands of several add-ins run at once.
    panes: Option<Rc<AddinPanes>>,
    /// The command closed `model`'s workbook. Whoever lent it keeps the session to the end of the command.
    closed: std::cell::Cell<bool>,
    /// The person pressed Escape while the command ran.
    escaped: std::cell::Cell<bool>,
    /// The other workbooks that the command has reached.
    others: std::cell::RefCell<Vec<(u64, Rc<WorkbookAutomation>)>>,
}

/// The sheets of each workbook have the same numbers. For an add-in, those of the workbooks that its command did not
/// begin with have the workbook's identity above this bit of the generation.
const BOOK_BIT: u32 = 12;
const CLOSED: &str = "dc-17spk.17: the workbook is closed";

impl AddinWorkbook {
    /// `objects` are the program's own, since an add-in can keep an object from one command to the next.
    pub fn new(model: Rc<WorkbookAutomation>, objects: Rc<AddinObjects>, panes: Option<Rc<AddinPanes>>) -> Self {
        let began = model.runtime().active_workbook();
        Self { model, began, objects, panes, closed: false.into(), escaped: false.into(), others: Default::default() }
    }

    /// The workbook in front, and the mark of its sheets.
    fn front(&self) -> Result<(Rc<WorkbookAutomation>, u32), String> {
        match self.model.runtime().active_workbook() {
            Some(active) if Some(active) != self.began => self.other(active),
            _ if self.closed.get() => Err(CLOSED.into()),
            _ => Ok((self.model.clone(), 0)),
        }
    }

    fn other(&self, workbook: u64) -> Result<(Rc<WorkbookAutomation>, u32), String> {
        if self.model.workbook_identity().is_ok_and(|own| own == workbook) && !self.closed.get() {
            return Ok((self.model.clone(), 0));
        }
        let mark = u32::try_from(workbook).ok().filter(|mark| *mark < 1 << (32 - BOOK_BIT));
        let mut others = self.others.borrow_mut();
        let model = others.iter().find(|(own, _)| *own == workbook).map(|(_, model)| model.clone()).or_else(|| {
            let model = self.model.model_beside(workbook)?;
            others.push((workbook, model.clone()));
            Some(model)
        });
        model.filter(|_| self.model.runtime().session_of(workbook).is_some()).zip(mark).ok_or_else(|| CLOSED.into())
    }

    /// Lend `model` its session, which only the workbook that the command began with has already.
    fn lent<T>(&self, model: &Rc<WorkbookAutomation>, call: impl FnOnce() -> T) -> Result<T, String> {
        if Rc::ptr_eq(model, &self.model) || model.is_lent() {
            return Ok(call());
        }
        let session = model.workbook_identity().ok().and_then(|own| self.model.runtime().session_of(own));
        let session = session.ok_or(CLOSED)?;
        let mut session = session.try_borrow_mut().map_err(|_| "dc-17spk.17: the workbook is busy")?;
        Ok(model.with_event_session(&mut session, false, call))
    }

    /// The workbook of a sheet, as an add-in has it, and the sheet as the workbook has it.
    fn home_of(&self, sheet: SheetId) -> Result<(Rc<WorkbookAutomation>, SheetId), String> {
        let mark = sheet.generation() >> BOOK_BIT;
        if mark == 0 {
            return if self.closed.get() { Err(CLOSED.into()) } else { Ok((self.model.clone(), sheet)) };
        }
        let own = SheetId::from_parts(sheet.slot(), sheet.generation() & ((1 << BOOK_BIT) - 1));
        self.other(mark.into()).map(|(model, _)| (model, own))
    }

    fn home_of_reference(&self, reference: &ReferenceLike) -> Result<(Rc<WorkbookAutomation>, ReferenceLike), String> {
        let sheet = reference.areas().first().ok_or("the reference is empty")?.sheet();
        let (model, own) = self.home_of(sheet)?;
        if reference.areas().iter().any(|area| area.sheet() != sheet) {
            return Err("dc-17spk.17: a reference to several sheets is not modelled".into());
        }
        Ok((model, on_sheet(reference, own)))
    }

    /// The operands as the workbook that they refer to has them, or else the one in front, and the mark of its sheets.
    fn addressed(&self, operands: &[CalcValue]) -> Result<(Rc<WorkbookAutomation>, u32, Vec<CalcValue>), String> {
        let sheets = || operands.iter().filter_map(|operand| operand.as_reference()).filter_map(|own| own.areas().first());
        let Some(first) = sheets().next().map(|area| area.sheet().generation() >> BOOK_BIT) else {
            let (model, mark) = self.front()?;
            return Ok((model, mark, operands.to_vec()));
        };
        if sheets().any(|area| area.sheet().generation() >> BOOK_BIT != first) {
            return Err("dc-17spk.17: references to several workbooks are not modelled".into());
        }
        let model = if first == 0 { self.model.clone() } else { self.other(first.into())?.0 };
        let own = operands.iter().map(|operand| match operand.as_reference() {
            Some(reference) => self.home_of_reference(reference).map(|(_, own)| CalcValue::reference(own)),
            None => Ok(operand.clone()),
        });
        Ok((model, first, own.collect::<Result<_, _>>()?))
    }
}

/// None where the sheet's own number reaches the mark: 4,096 sheets were deleted before it.
fn marked(sheet: SheetId, mark: u32) -> Option<SheetId> {
    (sheet.generation() >> BOOK_BIT == 0).then(|| SheetId::from_parts(sheet.slot(), sheet.generation() | mark << BOOK_BIT))
}

/// An answer of a workbook as an add-in gets it.
fn outward(answer: CalcValue, mark: u32) -> Result<CalcValue, String> {
    match answer.as_reference() {
        Some(own) => marked(own.areas()[0].sheet(), mark)
            .map(|sheet| CalcValue::reference(on_sheet(own, sheet)))
            .ok_or_else(|| "dc-17spk.17: a sheet after 4,096 deleted ones is not modelled for add-ins".into()),
        None => Ok(answer),
    }
}

fn on_sheet(reference: &ReferenceLike, sheet: SheetId) -> ReferenceLike {
    let moved = |at: CellKey| CellKey::new(sheet, at.row(), at.column()).expect("the cell is on the grid");
    let areas = reference.areas().iter().map(|area| GridArea::new(moved(area.first()), moved(area.last())).expect("the area was one"));
    ReferenceLike::from_areas(areas.collect()).expect("the reference had an area")
}

impl MacroWorkbook for AddinWorkbook {
    fn active_sheet(&self) -> Option<SheetId> {
        let (model, mark) = self.front().ok()?;
        self.lent(&model, || model.macro_sheet()).ok()?.and_then(|sheet| marked(sheet, mark))
    }
    fn sheet_name(&self, sheet: SheetId) -> Result<String, String> {
        let (model, own) = self.home_of(sheet)?;
        self.lent(&model, || model.sheet_with_book(own))?.map_err(|why| why.description())
    }
    fn sheet_named(&self, name: &str) -> Option<SheetId> {
        let named = |(model, mark): (Rc<WorkbookAutomation>, u32)| {
            self.lent(&model, || model.sheet_by_text(name)).ok()?.and_then(|sheet| marked(sheet, mark))
        };
        let front = self.front().ok().and_then(named);
        // A name without its workbook is one of the workbook in front.
        front.or_else(|| {
            let open = if name.starts_with('[') { self.model.runtime().held_workbook_ids() } else { Vec::new() };
            open.into_iter().find_map(|workbook| self.other(workbook).ok().and_then(named))
        })
    }
    fn read(&self, reference: &ReferenceLike) -> Result<CalcValue, String> {
        let (model, own) = self.home_of_reference(reference)?;
        self.lent(&model, || model.xl_coerce(&own))?.map_err(|why| why.description())
    }
    fn set(&self, destination: &ReferenceLike, value: Option<&CalcValue>) -> Result<(), String> {
        let (model, own) = self.home_of_reference(destination)?;
        self.lent(&model, || model.xl_set(&own, value))?.map_err(|why| why.description())
    }
    fn command(&self, function: i32, operands: &[CalcValue]) -> Result<Option<CalcValue>, (i32, String)> {
        if function == ALERT {
            // The SDK's Example sample shows what a cell holds by giving ALERT the reference.
            let read = |operand: &CalcValue| operand.as_reference().map_or_else(|| Ok(operand.clone()), |own| self.read(own));
            let operands = operands.iter().map(read).collect::<Result<Vec<_>, _>>().map_err(|why| (calc_xll_values::FAILED, why))?;
            return alert(&operands, |text, title, buttons| {
                self.objects.message(text, title, buttons).or_else(|| self.model.runtime().show_message(text, title, buttons))
            }).map(Some);
        }
        // DISPLAY without anything to change (Excel 16.0.20729).
        if function == DISPLAY && operands.iter().all(|own| own.is_missing() || own.is_empty()) {
            return Ok(Some(CalcValue::logical(true)));
        }
        let (model, _, operands) = self.addressed(operands).map_err(|why| (calc_xll_values::FAILED, why))?;
        let front = self.front().map_err(|why| (calc_xll_values::FAILED, why))?.0;
        if !Rc::ptr_eq(&model, &front) {
            let why = "dc-17spk.17: a command on cells of a workbook that is not in front is not modelled";
            return Err((calc_xll_values::FAILED, why.into()));
        }
        if function & 0x3FFF == FILE_CLOSE {
            // It closes the workbook in front, which can't close while it is lent.
            let ran = workbook_xlc(self.model.as_ref(), function, &operands);
            self.closed.set(Rc::ptr_eq(&front, &self.model) && ran.is_ok());
            return ran;
        }
        self.lent(&front, || workbook_xlc(front.as_ref(), function, &operands)).map_err(|why| (calc_xll_values::FAILED, why))?
    }
    fn interrupted(&self, keep: bool) -> bool {
        let escaped = self.escaped.get() | self.model.runtime().pump_once();
        self.escaped.set(escaped && keep);
        escaped
    }
    fn dialog(&self, table: &CalcValue, names: &dyn calc_xll_values::AddinNames) -> Result<CalcValue, (i32, String)> {
        use calc_xll_values::{FAILED, INVALID_FUNCTION};
        let failed = |why: String| (FAILED, why);
        let read = |own: CalcValue| own.as_reference().map_or_else(|| Ok(own.clone()), |cells| self.read(cells));
        let table = read(table.clone()).map_err(failed)?;
        let Some(cells) = table.as_array() else { return Ok(CalcValue::error(calc_value::WorksheetErrorCode::Value)) };
        let (model, _) = self.front().map_err(failed)?;
        let notation = ActiveNotation { workbook: self, model };
        let runtime = self.model.runtime();
        let files = runtime.dialog_box().is_some_and(|screen| screen.files);
        // Excel takes an array constant in the place of a name, and no reference.
        let constant = |text: &str| text.trim_start_matches('=').starts_with('{').then(|| self.evaluate(text).ok()).flatten();
        let list = |name: &str| names.value(name).and_then(|own| read(own).ok()).or_else(|| constant(name));
        let mut dialog = crate::c_api_dialog::Dialog::new(cells, list, &notation, files).map_err(failed)?;
        let screen = runtime.dialog_box().ok_or((INVALID_FUNCTION, "dc-yovfx: DIALOG.BOX needs a program with a window".to_owned()))?;
        let form = dialog.form();
        if !(screen.show)(&form, &mut |event| dialog.hear(event, &notation)) {
            return Err((INVALID_FUNCTION, "dc-yovfx: no window has shown this DIALOG.BOX to its end".into()));
        }
        for (name, chosen) in dialog.choices() {
            names.set(&name, chosen);
        }
        Ok(dialog.answer())
    }
    fn worksheet(&self, name: &str, operands: &[CalcValue]) -> Result<CalcValue, String> {
        let (model, mark, operands) = self.addressed(operands)?;
        let answer = self.lent(&model, || model.xl_worksheet(name, &operands))?.map_err(|why| why.description())?;
        outward(answer, mark)
    }
    fn evaluate(&self, expression: &str) -> Result<CalcValue, String> {
        let (model, mark) = self.front()?;
        let answer = self.lent(&model, || model.xl_evaluate(expression))?.map_err(|why| why.description())?;
        outward(answer, mark)
    }
    fn look(&self, function: i32, operands: &[CalcValue]) -> Result<CalcValue, (i32, String)> {
        use calc_xll_values::{FAILED, INVALID_COUNT, XLF_SELECTION, is_information};
        let failed = |why: calc_object_model::AutoError| (FAILED, why.description());
        let (model, mark, operands) = self.addressed(operands).map_err(|why| (FAILED, why))?;
        let outward = |answer| outward(answer, mark).map_err(|why| (FAILED, why));
        let ask = || {
            if is_information(function) {
                return model.xl_information(function, &operands).map_err(failed)?.and_then(outward);
            }
            if !operands.is_empty() {
                return Err((INVALID_COUNT, "ACTIVE.CELL and SELECTION take no arguments".into()));
            }
            if model.xl_chart_is_active().map_err(failed)? {
                // Excel answers the word for the selection, and for the active cell that of the worksheet that was last in front.
                return match function {
                    XLF_SELECTION => Ok(CalcValue::text(calc_value::ExcelText::from_interop_assignment("Chart"))),
                    _ => Err((FAILED, "dc-9x1fr: ACTIVE.CELL while a chart sheet is active is not modelled".into())),
                };
            }
            model.xl_selected(function == XLF_SELECTION).map(CalcValue::reference).map_err(failed).and_then(outward)
        };
        self.lent(&model, ask).map_err(|why| (FAILED, why))?
    }
    fn object(&self, operands: &[CalcValue]) -> CalcValue {
        self.objects.call(self.model.as_ref(), operands)
    }
    fn pane(&self, operands: &[CalcValue]) -> Result<CalcValue, (i32, String)> {
        self.panes.as_ref().ok_or_else(calc_xll_values::no_panes)?.call(operands)
    }
}

/// The notations of the workbook in front, relative to its active cell.
struct ActiveNotation<'a> {
    workbook: &'a AddinWorkbook,
    model: Rc<WorkbookAutomation>,
}

impl ActiveNotation<'_> {
    fn convert(&self, formula: &str, to_r1c1: bool, absolute: bool) -> Option<String> {
        use calc_object_model::{AutoValue, InvokeKind, ObjectModel};
        let model = &self.model;
        let ask = || {
            let application = model.application();
            let cell = match model.invoke_named(&application, "ActiveCell", InvokeKind::Get, &[]) {
                Ok(AutoValue::Object(cell)) => Some(cell),
                _ => None,
            };
            let (a1, r1c1) = (AutoValue::I4(1), AutoValue::I4(-4150));
            let (from, to) = if to_r1c1 { (a1, r1c1) } else { (r1c1, a1) };
            let kind = if absolute { AutoValue::I4(1) } else { AutoValue::Missing };
            let beside = cell.clone().map_or(AutoValue::Missing, AutoValue::Object);
            let told = [AutoValue::Text(ExcelText::from_interop_assignment(formula).into()), from, to, kind, beside];
            let converted = model.invoke_named(&application, "ConvertFormula", InvokeKind::Method, &told);
            if let Some(cell) = cell {
                model.released(&cell);
            }
            match converted {
                Ok(AutoValue::Text(text)) => Some(text.to_string_lossy()),
                _ => None,
            }
        };
        self.workbook.lent(model, ask).ok().flatten()
    }
}

impl crate::c_api_dialog::Notation for ActiveNotation<'_> {
    fn to_a1(&self, r1c1: &str) -> Option<String> {
        if r1c1.starts_with('=') {
            return self.convert(r1c1, false, false);
        }
        self.convert(&format!("={r1c1}"), false, false).map(|own| own.trim_start_matches('=').to_owned())
    }
    fn to_r1c1(&self, a1: &str, absolute: bool) -> Option<String> {
        self.convert(a1, true, absolute)
    }
}

/// `ALERT` (message_text, type_num, help_ref): 1 asks with OK and Cancel, 2 informs and 3 warns. FALSE says Cancel. An
/// array of texts asks for each. Answers of Excel 16.0.20729 of 26 Dec 2026.
fn alert(operands: &[CalcValue], show: impl Fn(&str, &str, i32) -> Option<i32>) -> Result<CalcValue, (i32, String)> {
    use calc_xll_values::{FAILED, INVALID_COUNT, INVALID_FUNCTION};
    let missing = CalcValue::missing();
    let (text, kind) = match operands {
        [] => (&missing, None),
        [text] => (text, None),
        [text, kind] => (text, Some(kind).filter(|kind| !kind.is_missing() && !kind.is_empty())),
        [_, _, _] => return Err((INVALID_FUNCTION, "dc-17spk.17: ALERT with a help topic is not modelled".into())),
        _ => return Err((INVALID_COUNT, "ALERT takes one to three operands".into())),
    };
    let kind = kind.map_or(Some(2.0), |kind| {
        kind.as_number().or_else(|| kind.as_logical().map(f64::from)).or_else(|| kind.as_text()?.to_string_lossy().trim().parse().ok())
    });
    // MsgBox's numbers: OK and Cancel with a question mark, and the marks for information and a warning.
    let buttons = match kind.map(f64::trunc) {
        Some(1.0) => 1 + 32,
        Some(2.0) => 64,
        Some(3.0) => 48,
        _ => return Err((FAILED, "ALERT knows the types 1, 2 and 3".into())),
    };
    let ask = |text: &CalcValue| {
        let text = match (text.as_text(), text.as_number(), text.as_logical()) {
            (Some(text), ..) => text.to_string_lossy(),
            (_, Some(number), _) => number.to_string(),
            (.., Some(yes)) => if yes { "TRUE" } else { "FALSE" }.into(),
            _ if text.is_missing() || text.is_empty() => String::new(),
            _ => return Err((FAILED, "ALERT shows a text".into())),
        };
        let pressed = show(&text, "DNA Calc", buttons)
            .ok_or_else(|| (INVALID_FUNCTION, "dc-17spk.17: ALERT needs a program with a window".to_owned()))?;
        Ok(CalcValue::logical(pressed == 1))
    };
    let Some(texts) = text.as_array() else { return ask(text) };
    let cells: Vec<_> = texts.iter_row_major().collect();
    let answers = cells.chunks(texts.shape().cols).map(|row| row.iter().map(|text| ask(text)).collect::<Result<Vec<_>, _>>());
    let answers = CalcArray::from_rows(answers.collect::<Result<_, _>>()?);
    answers.map(CalcValue::array).ok_or((FAILED, "ALERT shows a text".into()))
}

/// `FILE.CLOSE` (save_logical, route_logical) of the workbook that the command runs on. The one before it comes to
/// the front, and the command goes on there.
fn close_own(model: &WorkbookAutomation, operands: &[CalcValue]) -> Result<(), (i32, String)> {
    use calc_object_model::{AutoValue, InvokeKind};
    use calc_xll_values::{FAILED, INVALID_COUNT, INVALID_FUNCTION, INVALID_OPER};
    let failed = |why: calc_object_model::AutoError| (FAILED, why.description());
    let refused = |what: &str| (INVALID_FUNCTION, format!("dc-17spk.17: {what} is not modelled"));
    if operands.len() > 2 {
        return Err((INVALID_COUNT, "FILE.CLOSE takes at most two operands".into()));
    }
    if operands.get(1).is_some_and(|route| !route.is_missing()) {
        return Err(refused("FILE.CLOSE with a routing slip"));
    }
    let book = model.workbook_object().map_err(failed)?;
    let save = match operands.first().filter(|save| !save.is_missing()) {
        Some(save) => save.as_logical().or_else(|| save.as_number().map(|number| number != 0.0))
            .ok_or_else(|| (INVALID_OPER, "save_logical is TRUE or FALSE".to_owned()))?,
        None => match model.invoke_named(&book, "Saved", InvokeKind::Get, &[]).map_err(failed)? {
            AutoValue::Bool(true) => false,
            _ => return Err(refused("FILE.CLOSE that asks whether to save")),
        },
    };
    let runtime = model.runtime();
    let own = model.workbook_identity().map_err(failed)?;
    let open = |id: u64| runtime.session_of(id).is_some() && !runtime.is_addin(id);
    let next = runtime.workbook_before(own, open).or_else(|| runtime.held_workbook_ids().into_iter().rev().find(|id| *id != own && open(*id)));
    let next = next.ok_or_else(|| refused("FILE.CLOSE of the only open workbook"))?;
    let stopped = model.with_lent_session(|session| session.notify_before_close()).or_else(|| {
        Some(runtime.session_of(own)?.try_borrow_mut().ok()?.notify_before_close())
    });
    if stopped.ok_or_else(|| (FAILED, "the workbook is busy".to_owned()))? {
        return Err((FAILED, "a macro of the workbook stopped its closing".into()));
    }
    if save {
        model.invoke_named(&book, "Save", InvokeKind::Method, &[]).map_err(failed)?;
    }
    runtime.switch_workbook(next);
    runtime.detach_workbook(own);
    Ok(())
}

const FILE_CLOSE: i32 = 144;
const ALERT: i32 = calc_xll_values::XL_COMMAND | 118;
const DISPLAY: i32 = calc_xll_values::XL_COMMAND | 27;

#[cfg(test)]
mod alert_tests {
    use super::*;
    use calc_value::WorksheetErrorCode;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn alert_takes_the_operands_that_excel_takes() {
        let text = |text: &str| CalcValue::text(ExcelText::from_interop_assignment(text));
        let error = CalcValue::error(WorksheetErrorCode::Value);
        let ask = |operands: &[CalcValue]| alert(operands, |_, _, buttons| Some(if buttons == 33 { 2 } else { 1 })).map_err(|why| why.0);
        let (yes, no, number) = (CalcValue::logical(true), CalcValue::logical(false), CalcValue::number);
        for shown in [text("a"), number(1.5), yes.clone(), CalcValue::empty(), CalcValue::missing()] {
            assert_eq!(ask(&[shown]), Ok(yes.clone()));
        }
        assert_eq!(ask(&[]), Ok(yes.clone()));
        for kind in [yes.clone(), text("1"), number(1.)] {
            assert_eq!(ask(&[text("a"), kind]), Ok(no.clone()));
        }
        for kind in [CalcValue::empty(), number(2.7)] {
            assert_eq!(ask(&[text("a"), kind]), Ok(yes.clone()));
        }
        for kind in [error.clone(), number(4.), number(0.), text("a")] {
            assert_eq!(ask(&[text("a"), kind]), Err(calc_xll_values::FAILED));
        }
        assert_eq!(ask(&[error]), Err(calc_xll_values::FAILED));
    }
}
const ON_TIME: i32 = calc_xll_values::XL_COMMAND | 148;
const ON_KEY: i32 = calc_xll_values::XL_COMMAND | 168;
const ON_RECALC: i32 = calc_xll_values::XL_COMMAND | 227;

/// The commands that work on the program and not on a workbook, so that an add-in can call them while it opens too:
/// `ON.KEY`, `ON.TIME`, `ON.RECALC` and `ALERT`. `None` for any other. `workbook` is the one in front, `date` reads a
/// date or a time in a text. Answers of Excel 16.0.20729 (tests/fixtures/information/commands.tsv).
pub fn program_xlc(
    runtime: &crate::automation::HostRuntime,
    workbook: Option<u64>,
    date: impl Fn(&str) -> Option<f64>,
    function: i32,
    operands: &[CalcValue],
) -> Option<Result<Option<CalcValue>, (i32, String)>> {
    use calc_xll_values::{FAILED, INVALID_COUNT, INVALID_OPER};
    let most = match function {
        ALERT => return Some(alert(operands, |text, title, buttons| runtime.show_message(text, title, buttons)).map(Some)),
        ON_TIME => 4,
        ON_KEY | ON_RECALC => 2,
        _ => return None,
    };
    let workbook = workbook.unwrap_or_default();
    let operand = |at: usize| operands.get(at).filter(|operand| !operand.is_missing() && !operand.is_empty());
    let text = |at: usize| match operand(at) {
        None => Ok(None),
        Some(operand) => {
            let text = operand.as_text().ok_or_else(|| (INVALID_OPER, "a name or a key is a text".to_owned()))?;
            Ok(Some(text.to_string_lossy()))
        }
    };
    let time = |at: usize| match operand(at) {
        None => Ok(None),
        Some(operand) => {
            let time = operand.as_number().or_else(|| date(&operand.as_text()?.to_string_lossy()));
            time.map(Some).ok_or_else(|| (FAILED, "ON.TIME needs a time".to_owned()))
        }
    };
    let failed = |why: calc_object_model::AutoError| (FAILED, why.description());
    let run = || {
        if operands.len() > most {
            return Err((INVALID_COUNT, format!("it takes at most {most} operands")));
        }
        match function {
            ON_KEY => {
                let key = text(0)?.ok_or_else(|| (FAILED, "ON.KEY needs a key".to_owned()))?;
                runtime.set_key(workbook, &key, text(1)?).map_err(failed)?;
            }
            ON_TIME => {
                let when = time(0)?.ok_or_else(|| (FAILED, "ON.TIME needs a time".to_owned()))?;
                let procedure = text(1)?.filter(|name| !name.trim().is_empty());
                let procedure = procedure.ok_or_else(|| (FAILED, "ON.TIME needs a macro".to_owned()))?;
                let insert = match operand(3) {
                    None => true,
                    Some(insert) => insert.as_logical().or_else(|| insert.as_number().map(|number| number != 0.0))
                        .ok_or_else(|| (INVALID_OPER, "insert_logical is TRUE or FALSE".to_owned()))?,
                };
                runtime.set_time(workbook, procedure, when, time(2)?, insert).map_err(failed)?;
            }
            _ => runtime.set_after_calculation(workbook, text(0)?, text(1)?),
        }
        Ok(Some(CalcValue::logical(true)))
    };
    Some(run())
}

/// [`program_xlc`] for an add-in that opens or closes, when no workbook takes its commands.
pub fn opening_xlc(
    runtime: &crate::automation::HostRuntime,
    function: i32,
    operands: &[CalcValue],
) -> Result<Option<CalcValue>, (i32, String)> {
    let served = program_xlc(runtime, None, |_| None, function, operands);
    served.unwrap_or_else(|| Err((calc_xll_values::INVALID_FUNCTION, ": while an add-in opens or closes".into())))
        .map_err(|why| missing_xlc(runtime, function, why))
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
    let runtime = model.runtime();
    let own = model.workbook_identity().ok();
    if function & 0x3FFF == FILE_CLOSE && own.is_some() && own == runtime.active_workbook() {
        return close_own(model, &operands).map(|()| Some(CalcValue::logical(true))).map_err(|why| missing_xlc(&runtime, function, why));
    }
    let ran = program_xlc(&runtime, model.workbook_identity().ok(), |text| model.date_from_text(text), function, &operands)
        .unwrap_or_else(|| measured_xlc(model, function, &operands));
    ran.map_err(|why| missing_xlc(&runtime, function, why))
}

/// Note the command that `why` says DNA Calc lacks. The add-in gets what Excel gives for a command that failed.
fn missing_xlc(runtime: &crate::automation::HostRuntime, function: i32, (status, why): (i32, String)) -> (i32, String) {
    use calc_xll_values::{FAILED, INVALID_FUNCTION, XL_COMMAND, XL_INTL, XL_PROMPT};
    if status != INVALID_FUNCTION {
        return (status, why);
    }
    let name = calc_xll_values::command_name(function & !(XL_COMMAND | XL_INTL | XL_PROMPT)).unwrap_or("an unknown command");
    let form = why.split_once(": ").map_or(why.as_str(), |(_, form)| form);
    let missing = if form == NO_COMMAND { name.to_owned() } else { format!("{name} ({form})") };
    runtime.note_missing_command(&missing);
    (FAILED, format!("dc-17spk.17: DNA Calc does not have {missing} yet"))
}

const NO_COMMAND: &str = "the command is not modelled";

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
            format!("dc-17spk.17: {NO_COMMAND}"),
        )
    };
    let flags = function & (XL_INTL | XL_PROMPT);
    let command = command_for_callback((function & !flags) as u32).ok_or_else(unsupported)?;
    // ww17 C2, ww36 xlc9 and tests/fixtures/information/commands.tsv observed these forms from registered macros.
    match (command.xlm, flags, operands) {
        (
            "CALCULATE.DOCUMENT" | "CALCULATE.NOW" | "CALCULATION" | "CANCEL.COPY" | "CLEAR" | "COLUMN.WIDTH" | "COPY" | "CUT" | "DEFINE.NAME"
            | "DELETE.NAME" | "ECHO" | "EDIT.DELETE" | "FILE.CLOSE" | "FORMAT.NUMBER" | "FORMULA" | "FORMULA.ARRAY" | "FORMULA.GOTO"
            | "INSERT" | "NEW" | "OPTIONS.CALCULATION" | "PASTE" | "PASTE.SPECIAL" | "ROW.HEIGHT" | "SELECT" | "SELECT.SPECIAL"
            | "WORKBOOK.ACTIVATE" | "WORKBOOK.INSERT" | "WORKBOOK.NAME" | "WORKBOOK.SELECT" | "WORKSPACE",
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

    /// A reference field that begins with an address of a returned table names the same cells: `C3` is column 3 there, and
    /// `R2:R3` rows 2 and 3, though both are addresses in A1 notation too (repeat-reference of the reviewer's findings).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_dialog_given_its_own_answer_keeps_the_reference() {
        use super::{AddinObjects, AddinWorkbook, DialogScreen, DialogStep};
        use calc_value::CalcArray;
        use calc_xll_values::MacroWorkbook;
        use std::collections::BTreeMap;
        let file = include_bytes!("../tests/fixtures/dc_09v/formats.xlsx").to_vec();
        let session = HostSession::open(Arc::new(MemorySource::new(file)), &OpenPolicy::default(), HostOptions::default()).unwrap();
        let sheet = session.host().sheets()[0].name().text().to_string_lossy().to_string();
        let host = Rc::new(Host { session: RefCell::new(session), events: Cell::new(true) });
        let model = Rc::new(WorkbookAutomation::new(host.clone()));
        model.context_changed(&host.session.borrow());
        // What the person types in the next box, and what the box began with.
        let (typed, began) = (Rc::new(RefCell::new(None::<String>)), Rc::new(RefCell::new(String::new())));
        let (types, begins) = (typed.clone(), began.clone());
        model.runtime().set_dialog_box(DialogScreen { files: false, show: Rc::new(move |form, send| {
            *begins.borrow_mut() = form.to_owned();
            if let Some(value) = types.borrow_mut().take() {
                assert!(matches!(send(&serde_json::json!({ "event": "changed", "id": "item1", "value": value }).to_string()), DialogStep::Wait));
            }
            matches!(send(r#"{"event":"accept"}"#), DialogStep::Close)
        }) });
        let workbook = AddinWorkbook::new(model, Rc::new(AddinObjects::default()), None);
        let names = RefCell::new(BTreeMap::new());
        let names = calc_xll_values::OwnNames(&names, |names| names);
        let text = |text: &str| CalcValue::text(ExcelText::from_interop_assignment(text));
        let table = |first: &str| {
            let mut rows = vec![vec![CalcValue::empty(); 7]; 3];
            (rows[0][3], rows[0][4], rows[0][5]) = (CalcValue::number(300.), CalcValue::number(200.), text("Sales"));
            (rows[1][0], rows[1][6]) = (CalcValue::number(10.), text(first));
            (rows[2][0], rows[2][5]) = (CalcValue::number(1.), text("OK"));
            CalcValue::array(CalcArray::from_rows(rows).unwrap())
        };
        let answer = |table: &CalcValue| {
            let answer = workbook.dialog(table, &names).unwrap();
            let own = answer.as_array().unwrap().iter_row_major().nth(13).unwrap().as_text().unwrap().to_string_lossy().to_string();
            (answer, own)
        };
        let named = format!("{sheet}!$C:$C");
        for (chosen, address) in [
            ("$C$2:$C$3", "R2C3:R3C3".to_owned()), ("$C$1:$C$1048576", "R1C3:R1048576C3".into()), ("$C:$C", "C3".into()), ("$B:$D", "C2:C4".into()),
            ("$2:$2", "R2".into()), ("$2:$3", "R2:R3".into()), ("C3", "R3C3".into()), ("R2", "R2C18".into()), (&named, format!("{sheet}!C3")),
        ] {
            *typed.borrow_mut() = Some(chosen.into());
            let (first, own) = answer(&table(""));
            assert_eq!(own, address, "{chosen}");
            assert_eq!(answer(&first).1, address, "{chosen}, given again: {}", began.borrow());
        }
        // An address that is none in R1C1 notation still counts as one in A1.
        for (given, address) in [("A1", "R1C1"), ("$B$2:$C$4", "R2C2:R4C3"), ("B:D", "C2:C4"), ("2:3", "R2:R3"), ("AB12", "R12C28"), ("R3C2", "R3C2")] {
            assert_eq!(answer(&table(given)).1, address, "{given}: {}", began.borrow());
        }
    }
}
