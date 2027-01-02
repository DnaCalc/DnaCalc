//! The host's side against a stand-in add-in, which speaks the bytes `guest.js` speaks. The real one runs in
//! the page's browser smoke (`page_xll.c`).

use crate::wire::{In, Out};
use crate::{AddinLink, MacroWorkbook, PageXll, Serve};
use calc_fml::CallableTable;
use calc_func::{ReferenceRead, UserFunctionContext, UserFunctionStep, UserInvocationFrame};
use calc_value::{CalcValue, CellKey, ExcelText, GridArea, IdAllocator, ReferenceLike, SheetId, WorksheetErrorCode};
use calc_xll_values::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

fn text(text: &str) -> CalcValue {
    CalcValue::text(ExcelText::from_interop_assignment(text))
}

/// One `Excel12` call as an add-in makes it: the status, and the result's bytes.
fn excel12(serve: &mut dyn FnMut(&[u8]) -> Vec<u8>, function: i32, args: &[Vec<u8>]) -> (i32, Vec<u8>) {
    let mut call = Out::default();
    call.i32(function);
    call.u8(1);
    call.u32(args.len() as u32);
    call.0.extend(args.concat());
    let answer = serve(&call.0);
    let mut answer = In(&answer);
    let status = answer.i32().unwrap();
    let result = if answer.u8().unwrap() == 1 { answer.0.to_vec() } else { Vec::new() };
    (status, result)
}

fn plain(value: &CalcValue) -> Vec<u8> {
    let mut out = Out::default();
    out.value(value, &mut SheetMap::default()).unwrap();
    out.0
}

fn name(text: &mut In) -> String {
    let count = text.u32().unwrap() as usize;
    let (units, rest) = text.0.split_at(2 * count);
    text.0 = rest;
    String::from_utf16(&units.chunks_exact(2).map(|u| u16::from_le_bytes([u[0], u[1]])).collect::<Vec<_>>()).unwrap()
}

type Functions = &'static [(&'static str, &'static str)];

/// Registers its functions in xlAutoOpen. A procedure's name says what it does.
struct StandIn {
    functions: Functions,
    /// The arguments the last function was called with.
    given: RefCell<Vec<u8>>,
    /// What the calls it made from its functions answered.
    answers: RefCell<Vec<(i32, Vec<u8>)>>,
    /// What it has returned with xlAsyncReturn.
    settled: RefCell<Vec<(u64, Result<Vec<u8>, String>)>>,
    ended: Cell<bool>,
}

impl StandIn {
    fn new(functions: Functions) -> Rc<Self> {
        Rc::new(Self { functions, given: RefCell::default(), answers: RefCell::default(), settled: RefCell::default(), ended: Cell::new(false) })
    }
}

impl AddinLink for StandIn {
    fn take_settled(&self) -> Vec<(u64, Result<Vec<u8>, String>)> {
        self.settled.take()
    }
    fn ended(&self) -> bool {
        self.ended.get()
    }
    fn request(&self, request: &[u8], serve: Serve<'_>) -> Result<Vec<u8>, String> {
        let mut request = In(request);
        let op = request.u8().unwrap();
        let procedure = name(&mut request);
        if op == 0 {
            return Ok(vec![u8::from(self.functions.iter().any(|(own, _)| *own == procedure))]);
        }
        if op == 1 {
            let mut ok = 1;
            if procedure == "xlAutoOpen" {
                // Excel-DNA asks for a menu of its own before it makes it: #N/A while there is none.
                let asked = [plain(&CalcValue::number(1.)), plain(&text("Tools of mine")), plain(&CalcValue::number(0.))];
                assert_eq!(excel12(serve, XLF_GET_BAR, &asked), (SUCCESS, plain(&CalcValue::error(WorksheetErrorCode::NA))));
                let (_, file) = excel12(serve, XL_GET_NAME, &[]);
                for (own, types) in self.functions {
                    let worksheet = own.to_uppercase();
                    // Without argument names; the sixth says that it is a command.
                    let kind = CalcValue::number(if *own == "Edit" { 2. } else { 1. });
                    let args = [text(own), text(types), text(&worksheet), CalcValue::missing(), kind];
                    let args: Vec<_> = std::iter::once(file.clone()).chain(args.iter().map(plain)).collect();
                    ok &= i32::from(excel12(serve, XLF_REGISTER, &args).0 == SUCCESS);
                }
            }
            return Ok([vec![1], ok.to_le_bytes().to_vec()].concat());
        }
        for _ in 0..request.u32().unwrap() {
            name(&mut request);
        }
        let args = request.0.to_vec();
        *self.given.borrow_mut() = args.clone();
        let answer = |reply: (i32, Vec<u8>)| {
            self.answers.borrow_mut().push(reply.clone());
            if reply.0 == SUCCESS { reply.1 } else { plain(&CalcValue::error(WorksheetErrorCode::NA)) }
        };
        Ok(match procedure.as_str() {
            "Read" => {
                let read = answer(excel12(serve, XL_COERCE, &[args]));
                // Whatever an add-in asks after a cell that is not ready, it hears the same again.
                self.answers.borrow_mut().push(excel12(serve, XLF_CALLER, &[]));
                read
            }
            "Caller" => answer(excel12(serve, XLF_CALLER, &[])),
            "Command" => answer(excel12(serve, XLC_MESSAGE, &[])),
            "Sheet" => {
                // An xltypeSRef that names no cells, as Excel-DNA asks for the current sheet.
                answer(excel12(serve, XL_SHEET_ID, &[vec![11]]));
                args
            }
            "Edit" => {
                // The active sheet's B2 gets one more than it shows, then an object call and a command of Excel's.
                answer(excel12(serve, XL_SHEET_ID, &[]));
                let here = vec![[10u8].to_vec(), [1u32, 1, 1, 1].iter().flat_map(|n| n.to_le_bytes()).collect()].concat();
                answer(excel12(serve, XL_COERCE, std::slice::from_ref(&here)));
                answer(excel12(serve, XL_SET, &[here, plain(&CalcValue::number(8.))]));
                answer(excel12(serve, XL_DNA_OBJECT, &[plain(&CalcValue::number(0.))]));
                answer(excel12(serve, XL_DNA_PANE, &[plain(&text("Order"))]));
                // The list of a dialog box is a name that the add-in sets.
                answer(excel12(serve, XLF_SET_NAME, &[plain(&text("Fruit")), plain(&text("Fig"))]));
                answer(excel12(serve, XLF_DIALOG_BOX, &[plain(&text("a table"))]));
                answer(excel12(serve, XL_COMMAND | 141, &[]))
            }
            "RegistrationInfo_1" => {
                let mut row = vec![CalcValue::empty(); 11];
                for (column, own) in [(3, "ECHO"), (4, "[what]"), (9, "Says it again"), (10, "Anything")] {
                    row[column] = text(own);
                }
                let mut head = vec![CalcValue::empty(); 11];
                (head[0], head[1]) = (text("Tools.wasm"), CalcValue::number(1.));
                plain(&CalcValue::array(calc_value::CalcArray::from_rows(vec![head, row]).unwrap()))
            }
            "Alert" => answer(excel12(serve, XL_COMMAND | 118, &[])),
            // GET.CELL(5, the argument), and GET.WORKSPACE with an argument too many.
            "Look" | "LookPlain" => answer(excel12(serve, XLF_GET_CELL, &[plain(&CalcValue::number(5.)), args])),
            "Many" => answer(excel12(serve, XLF_GET_WORKSPACE, &[plain(&CalcValue::number(1.)), args])),
            "Nested" => answer(excel12(serve, XL_UDF, &[plain(&text("echo")), args])),
            "Nowhere" => {
                // xlSet and EVALUATE of `!A1` from a worksheet function, xlUDF of an error, and an error number Excel doesn't have.
                answer(excel12(serve, XL_SET, &[args, plain(&CalcValue::number(8.))]));
                answer(excel12(serve, XLF_EVALUATE, &[plain(&text("!A1"))]));
                answer(excel12(serve, XL_UDF, &[plain(&CalcValue::error(WorksheetErrorCode::Ref))]));
                let mut unknown = Out::default();
                unknown.error(32);
                unknown.0
            }
            "Fails" => return Err("the add-in stopped working: unreachable".into()),
            "Missing" => plain(&CalcValue::missing()),
            _ => args,
        })
    }
}

/// A formula in B2 whose cells are all 7, or are not calculated yet.
struct Formula {
    cell: CellKey,
    pending: bool,
    refused: Vec<&'static str>,
    /// What a call that waits has been answered.
    result: Option<(u64, CalcValue)>,
}

impl Formula {
    fn new() -> Self {
        let sheet = IdAllocator::<SheetId>::new().issue().unwrap();
        Self { cell: CellKey::new(sheet, 2, 2).unwrap(), pending: false, refused: Vec::new(), result: None }
    }

    fn reference(&self) -> CalcValue {
        CalcValue::reference(ReferenceLike::area(GridArea::cell(CellKey::new(self.cell.sheet(), 5, 3).unwrap())))
    }

    fn call(&mut self, functions: &CallableTable, function: &str, args: &[CalcValue]) -> Result<CalcValue, String> {
        let function = functions.resolve(functions.bind(None, function).unwrap()).unwrap().clone();
        function.call_with_context(args, self)
    }
}

impl UserFunctionContext for Formula {
    fn information(&mut self, function: i32, operands: &[CalcValue], home: Option<SheetId>) -> Result<CalcValue, (i32, String)> {
        assert_eq!((function, operands.len(), home), (XLF_GET_CELL, 2, None));
        Ok(CalcValue::number(7.))
    }
    fn take_async_result(&mut self, request: u64) -> Option<CalcValue> {
        self.result.take_if(|(answered, _)| *answered == request).map(|(_, value)| value)
    }
    fn caller(&self) -> Option<CellKey> {
        Some(self.cell)
    }
    fn refuse(&mut self, reason: &'static str) -> String {
        self.refused.push(reason);
        reason.into()
    }
    fn values_of(&mut self, _: &ReferenceLike) -> Result<CalcValue, String> {
        Ok(CalcValue::number(7.))
    }
    fn read_reference(&mut self, reference: &ReferenceLike) -> Result<ReferenceRead, String> {
        if self.pending { Ok(ReferenceRead::Pending) } else { self.values_of(reference).map(ReferenceRead::Value) }
    }
    fn worksheet_function(&mut self, name: &str, args: &[CalcValue]) -> Result<CalcValue, String> {
        worksheet_value(name, args)
    }
}

fn open(addin: &Rc<StandIn>) -> (PageXll, CallableTable) {
    let xll = PageXll::open("Tools.wasm", addin.clone()).unwrap();
    let functions = xll.functions().unwrap();
    (xll, functions)
}

/// A function's bare name can be passed on and called, as with a native add-in. Two add-ins keep their functions apart.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_function_is_called_through_a_name_for_it() {
    use calc_host::{HostSession, MemorySource, ProjectedValue, ProjectionRequest, SkinIntent, blank_package, project};

    let (first, numbers) = open(&StandIn::new(&[("Echo", "BB")]));
    let (second, words) = open(&StandIn::new(&[("Words", "QC%"), ("Twin", "BB")]));
    let mut functions = CallableTable::new();
    functions.add_from(&numbers).unwrap();
    functions.add_from(&words).unwrap();
    let mut book =
        HostSession::open(std::sync::Arc::new(MemorySource::new(blank_package())), &Default::default(), Default::default()).unwrap();
    book.set_user_functions(functions);
    let sheet = book.host().sheets()[0].id();
    let cases = [
        ("=ECHO(47)", CalcValue::number(47.)),
        ("=LET(g,ECHO,g(47))", CalcValue::number(47.)),
        ("=LAMBDA(f,f(47))(ECHO)", CalcValue::number(47.)),
        ("=LET(g,LAMBDA(x,ECHO(x)),g(47))", CalcValue::number(47.)),
        ("=IFERROR(LET(g,ECHO,g(47)),0)", CalcValue::number(47.)),
        ("=LET(g,ECHO+0,g(47))", CalcValue::number(47.)),
        ("=INDEX(MAP({1,2},LAMBDA(n,LET(g,ECHO,g(n)))),2)", CalcValue::number(2.)),
        // The first function of each add-in in one formula: a number and a text.
        ("=LET(n,ECHO,w,WORDS,TYPE(n(1.5))&TYPE(w(1.5))&w(n(1.5)))", text("121.5")),
        ("=LET(w,WORDS,n,ECHO,twice,TWIN,TYPE(w(1.5))&TYPE(n(1.5))&twice(3))", text("213")),
        ("=ISNUMBER(ECHO)", CalcValue::logical(true)),
        ("=ECHO=TWIN", CalcValue::logical(false)),
        ("=ERROR.TYPE(INDEX(MAP({1,2},ECHO),1))", CalcValue::number(3.)),
    ];
    for (row, (formula, expected)) in (1..).zip(cases) {
        let at = CellKey::new(sheet, row, 1).unwrap();
        assert!(book.dispatch(SkinIntent::EnterCell { at, text: formula.into() }).accepted(), "{formula}");
        while book.has_pending_calculation() {
            book.advance_calculation();
        }
        let page = project(book.host(), &ProjectionRequest { cells: vec![at] }).unwrap();
        let ProjectedValue::Calculated { value, .. } = page.cells()[0].value() else { panic!("{formula} is not calculated") };
        assert_eq!(*value, expected, "{formula}");
    }
    first.close();
    second.close();
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn an_add_in_is_asked_what_it_says_of_its_functions() {
    let (xll, functions) = open(&StandIn::new(&[("Echo", "QQ"), ("RegistrationInfo_1", "QQ")]));
    let echo = functions.descriptor(None, "ECHO").unwrap();
    assert_eq!((echo.signature().as_str(), echo.description.as_str()), ("ECHO([what])", "Says it again"));
    assert_eq!(echo.parameters[0].description, "Anything");
    assert!(xll.notes().is_empty());
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn an_add_in_registers_its_functions_and_loses_them_when_it_closes() {
    let addin = StandIn::new(&[("Echo", "QQ"), ("Later", ">QX")]);
    let (xll, functions) = open(&addin);
    assert_eq!(xll.names(), ["ECHO", "LATER"]);
    assert!(xll.notes().is_empty(), "{:?}", xll.notes());

    let mut formula = Formula::new();
    assert_eq!(formula.call(&functions, "echo", &[text("a")]).unwrap(), text("a"));
    assert_eq!(formula.call(&functions, "_xll.ECHO", &[CalcValue::number(2.)]).unwrap(), CalcValue::number(2.));
    // An omitted argument arrives as xltypeMissing, and a result of that type shows 0.
    assert_eq!(formula.call(&functions, "ECHO", &[]).unwrap(), CalcValue::number(0.));
    assert_eq!(addin.given.borrow()[0], 6);
    // Only a calculation can wait: what calls a function for its value at once cannot.
    assert!(formula.call(&functions, "LATER", &[]).is_err());
    assert_eq!(formula.refused, ["an XLL invocation capability is not modelled"]);

    assert!(xll.close().is_empty());
    assert_eq!(formula.call(&functions, "ECHO", &[]).unwrap(), CalcValue::error(WorksheetErrorCode::Name));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn arguments_become_the_registered_types() {
    let addin = StandIn::new(&[("Echo", "BB"), ("Short", "II"), ("Words", "C%C%"), ("Area", "QU")]);
    let (_xll, functions) = open(&addin);
    let mut formula = Formula::new();
    let given = || addin.given.borrow().clone();
    let bad = CalcValue::error(WorksheetErrorCode::Value);

    assert_eq!(formula.call(&functions, "ECHO", &[text("12")]).unwrap(), CalcValue::number(12.));
    let cell = formula.reference();
    assert_eq!(formula.call(&functions, "ECHO", &[cell.clone()]).unwrap(), CalcValue::number(7.));
    // Text that is no number, and any error, end the call before the add-in is entered.
    addin.given.borrow_mut().clear();
    assert_eq!(formula.call(&functions, "ECHO", &[text("x")]).unwrap(), bad);
    assert_eq!(formula.call(&functions, "ECHO", &[CalcValue::error(WorksheetErrorCode::Div0)]).unwrap(), bad);
    assert!(given().is_empty());

    assert_eq!(formula.call(&functions, "SHORT", &[CalcValue::number(-2.9)]).unwrap(), CalcValue::number(-3.));
    let too_large = formula.call(&functions, "SHORT", &[CalcValue::number(40_000.)]).unwrap();
    assert_eq!(too_large, CalcValue::error(WorksheetErrorCode::Num));
    assert_eq!(formula.call(&functions, "WORDS", &[CalcValue::number(1.5)]).unwrap(), text("1.5"));
    // A reference on the caller's sheet stays one, and comes back as one.
    assert_eq!(formula.call(&functions, "AREA", &[cell.clone()]).unwrap(), cell);
    assert_eq!(given()[0], 10);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_reference_without_cells_still_means_the_current_sheet() {
    let addin = StandIn::new(&[("Sheet", "QU")]);
    let (_xll, functions) = open(&addin);
    let mut formula = Formula::new();
    let cell = formula.reference();
    addin.answers.borrow_mut().clear();
    assert_eq!(formula.call(&functions, "SHEET", &[cell]).unwrap(), formula.reference());
    assert_eq!(addin.answers.borrow()[0].0, SUCCESS);
    assert!(formula.refused.is_empty());
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_cell_that_is_not_calculated_yet_discards_the_call() {
    let addin = StandIn::new(&[("Read", "QU")]);
    let (_xll, functions) = open(&addin);
    let mut formula = Formula::new();
    let cell = formula.reference();
    assert_eq!(formula.call(&functions, "READ", &[cell.clone()]).unwrap(), CalcValue::number(7.));

    formula.pending = true;
    addin.answers.borrow_mut().clear();
    assert_eq!(formula.call(&functions, "READ", &[cell]).unwrap_err(), UNCALCED_RETURN);
    let value_error = plain(&CalcValue::error(WorksheetErrorCode::Value));
    // The next call hears 64 too, and its result operand is left alone.
    assert_eq!(*addin.answers.borrow(), [(UNCALCED, value_error), (UNCALCED, Vec::new())]);
    assert!(formula.refused.is_empty());
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn callbacks_answer_as_excel_does_or_refuse_the_formula() {
    let addin = StandIn::new(&[
        ("Echo", "QQ"),
        ("Caller", "Q"),
        ("Command", "Q"),
        ("Alert", "Q#"),
        ("Nested", "QQ"),
        ("Fails", "Q"),
        ("Missing", "Q"),
        ("Nowhere", "QU"),
    ]);
    let (_xll, functions) = open(&addin);
    let mut formula = Formula::new();
    let here = CalcValue::reference(ReferenceLike::cell(formula.cell));
    assert_eq!(formula.call(&functions, "CALLER", &[]).unwrap(), here);
    assert_eq!(formula.call(&functions, "NESTED", &[text("in")]).unwrap(), text("in"));
    assert_eq!(formula.call(&functions, "MISSING", &[]).unwrap(), CalcValue::number(0.));

    // Excel 16.0.20729: yes to the first, and nothing changes; #VALUE! for the second and beside the third's status.
    let there = formula.reference();
    assert_eq!(formula.call(&functions, "NOWHERE", &[there]).unwrap(), CalcValue::error(WorksheetErrorCode::Num));
    let value = plain(&CalcValue::error(WorksheetErrorCode::Value));
    let heard = addin.answers.borrow().iter().rev().take(3).rev().cloned().collect::<Vec<_>>();
    assert_eq!(heard, [(SUCCESS, plain(&CalcValue::logical(true))), (SUCCESS, value.clone()), (INVALID_OPER, value)]);
    assert!(formula.refused.is_empty());

    // Excel itself denies a command to an ordinary function: status 2, and the formula keeps its result.
    assert_eq!(formula.call(&functions, "COMMAND", &[]).unwrap(), CalcValue::error(WorksheetErrorCode::NA));
    assert_eq!(addin.answers.borrow().last().unwrap().0, INVALID_FUNCTION);
    assert!(formula.refused.is_empty());
    // It serves one to a macro-type function, and a page cannot.
    formula.call(&functions, "ALERT", &[]).unwrap();
    assert_eq!(formula.refused, ["an XLL callback is not modelled"]);

    assert_eq!(formula.call(&functions, "FAILS", &[]).unwrap_err(), "the add-in stopped working: unreachable");
}

/// Excel 16.0.20625: only a macro-type function gets them, the others status 2.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn the_information_functions_answer_a_macro_type_function() {
    let addin = StandIn::new(&[("Look", "QU#"), ("LookPlain", "QU"), ("Many", "QQ#")]);
    let (_xll, functions) = open(&addin);
    let mut formula = Formula::new();
    let there = formula.reference();
    assert_eq!(formula.call(&functions, "LOOK", &[there.clone()]).unwrap(), CalcValue::number(7.));
    formula.call(&functions, "LOOKPLAIN", &[there]).unwrap();
    assert_eq!(addin.answers.borrow().last().unwrap().0, INVALID_FUNCTION);
    formula.call(&functions, "MANY", &[CalcValue::number(1.)]).unwrap();
    assert_eq!(addin.answers.borrow().last().unwrap().0, INVALID_COUNT);
    assert!(formula.refused.is_empty());
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn an_add_in_that_cannot_register_does_not_load() {
    // `Q%` is no type.
    let why = PageXll::open("Tools.wasm", StandIn::new(&[("Echo", "Q%")])).err().unwrap();
    assert!(why.contains("could not start") && why.contains("Q%"), "{why}");
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn an_asynchronous_function_answers_when_the_add_in_returns_its_value() {
    let addin = StandIn::new(&[("Later", ">QBX")]);
    let (xll, functions) = open(&addin);
    let mut formula = Formula::new();
    let later = functions.resolve(functions.bind(None, "LATER").unwrap()).unwrap().clone();
    let start = |formula: &mut Formula, value: CalcValue| {
        let frame = UserInvocationFrame::new(None, Rc::new(()));
        let mut call = later.begin_call(&[text("a"), value], frame, formula).unwrap().unwrap();
        let step = call.resume(formula, 1).unwrap();
        (call, step)
    };
    let waits = |step: UserFunctionStep| match step {
        UserFunctionStep::Awaiting { request } => request,
        step => panic!("{step:?}"),
    };
    let (mut first, step) = start(&mut formula, CalcValue::number(3.));
    let one = waits(step);
    // The add-in gets its two arguments and the request in place of its handle.
    let expected = [plain(&text("a")), plain(&CalcValue::number(3.)), plain(&CalcValue::number(one as f64))].concat();
    assert_eq!(*addin.given.borrow(), expected);
    assert!(xll.take_settled().is_empty());

    let (second, step) = start(&mut formula, CalcValue::number(4.));
    let two = waits(step);
    drop(second);
    // The second formula was edited meanwhile: only the first has something to take.
    *addin.settled.borrow_mut() = vec![(two, Ok(plain(&CalcValue::number(8.)))), (one, Ok(plain(&CalcValue::number(6.))))];
    formula.result = xll.take_settled().pop();
    assert!(xll.take_settled().is_empty());
    assert!(matches!(first.resume(&mut formula, 1), Ok(UserFunctionStep::Complete(value)) if value == CalcValue::number(6.)));

    // An argument without a value of its type never reaches the add-in.
    let (_, step) = start(&mut formula, text("no number"));
    assert!(matches!(step, UserFunctionStep::Complete(value) if value == CalcValue::error(WorksheetErrorCode::Value)));

    let (_third, step) = start(&mut formula, CalcValue::number(5.));
    addin.ended.set(true);
    assert_eq!(xll.take_settled(), [(waits(step), CalcValue::error(WorksheetErrorCode::Value))]);
}

/// A workbook of one sheet whose cells are all 7.
struct Desk {
    sheet: SheetId,
    done: RefCell<Vec<String>>,
}

impl MacroWorkbook for Desk {
    fn active_sheet(&self) -> Option<SheetId> {
        Some(self.sheet)
    }
    fn sheet_name(&self, _: SheetId) -> Result<String, String> {
        Ok("[Book1]Sheet1".into())
    }
    fn sheet_named(&self, name: &str) -> Option<SheetId> {
        (name == "Sheet1").then_some(self.sheet)
    }
    fn read(&self, _: &ReferenceLike) -> Result<CalcValue, String> {
        Ok(CalcValue::number(7.))
    }
    fn set(&self, destination: &ReferenceLike, value: Option<&CalcValue>) -> Result<(), String> {
        let at = destination.areas()[0].first();
        assert_eq!(at.sheet(), self.sheet);
        let value = value.and_then(CalcValue::as_number);
        self.done.borrow_mut().push(format!("R{}C{} = {value:?}", at.row(), at.column()));
        Ok(())
    }
    fn command(&self, function: i32, _: &[CalcValue]) -> Result<Option<CalcValue>, (i32, String)> {
        self.done.borrow_mut().push(format!("command {}", function & !XL_COMMAND));
        Ok(Some(CalcValue::logical(true)))
    }
    fn look(&self, function: i32, _: &[CalcValue]) -> Result<CalcValue, (i32, String)> {
        self.done.borrow_mut().push(format!("look {function}"));
        Ok(CalcValue::logical(true))
    }
    fn object(&self, operands: &[CalcValue]) -> CalcValue {
        self.done.borrow_mut().push(format!("object call of {}", operands.len()));
        CalcValue::number(1.)
    }
    fn pane(&self, operands: &[CalcValue]) -> Result<CalcValue, (i32, String)> {
        self.done.borrow_mut().push(format!("pane call of {}", operands.len()));
        Ok(CalcValue::logical(true))
    }
    fn dialog(&self, table: &CalcValue, names: &dyn calc_xll_values::AddinNames) -> Result<CalcValue, (i32, String)> {
        assert_eq!((names.value("FRUIT"), names.value("NUTS")), (Some(text("Fig")), None));
        names.set("Nuts", CalcValue::number(2.));
        assert_eq!(names.value("NUTS"), Some(CalcValue::number(2.)));
        self.done.borrow_mut().push("dialog box".into());
        Ok(table.clone())
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_command_works_on_the_workbook_it_is_run_on() {
    let addin = StandIn::new(&[("Edit", "J"), ("Echo", "QQ")]);
    let (xll, functions) = open(&addin);
    assert_eq!((xll.commands(), xll.names()), (vec!["EDIT".to_owned()], vec!["ECHO".to_owned()]));
    assert!(functions.bind(None, "EDIT").is_none());
    let desk = Desk { sheet: Formula::new().cell.sheet(), done: RefCell::default() };
    xll.run("Edit", &desk).unwrap();
    assert_eq!(*desk.done.borrow(), ["R2C2 = Some(8.0)", "object call of 1", "pane call of 1", "dialog box", "command 141"]);
    let answers = addin.answers.take();
    assert!(answers.iter().all(|(status, _)| *status == SUCCESS), "{answers:?}");
    assert_eq!(answers[1].1, plain(&CalcValue::number(7.)));
    assert!(xll.run("Echo", &desk).unwrap_err().contains("no command Echo"));
}
