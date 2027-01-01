//! One Excel formula as a C library, `include/dnacalc_formulas.h`: its value, its steps, and help for an editor. It holds
//! a [`Session`], the level-zero host of the Formula Explorer.
#![allow(clippy::missing_safety_doc)]

pub mod session;

pub use dnacalc_functions as functions;

use calc_fml::{FormatProfile, RecordedNodes, assist, parse_formula};
use calc_formula_host::{Diagnostic, Session, display};
use calc_formula_kernel::parts::{self, PartEvaluator};
use calc_formula_kernel::result::formatted_text;
use calc_func::locale::DateSystem;
use calc_value::{CalcArray, CalcValue, ExcelText};
use functions::value::{ARRAY, BOOL, Builder, DATE, EMPTY, ERROR, MISSING, NUMBER, Payload, RANGE, TEXT, Table, Value, days};
use functions::{
    Done, Engine, Fault, NOT_MODELLED, Part, bad, give, on, refused, text, value_error, values,
};
use session::answer;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::ffi::c_void;
use std::rc::Rc;

pub struct Formula {
    engine: *const Engine,
    session: RefCell<Session>,
    /// The calculation that gave the last value, which its steps and the cells it read belong to.
    last: RefCell<Option<Ran>>,
}

/// One calculation of a formula.
#[derive(Clone)]
struct Ran {
    value: CalcValue,
    nodes: RecordedNodes,
    reads: Vec<String>,
}

/// The formulas an engine holds, by their addresses.
#[derive(Default)]
struct Formulas(RefCell<BTreeMap<usize, Box<Formula>>>);

impl Part for Formulas {
    fn functions_changed(&self, engine: &Engine) -> Done<()> {
        for formula in self.0.borrow().values() {
            formula
                .session
                .borrow_mut()
                .set_user_functions(session::functions(engine));
            formula.last.take();
        }
        Ok(())
    }
}

/// The places of a formula's text, in UTF-16 code units, by its length.
pub struct Places(usize);

impl Places {
    pub fn of(text: &str) -> Self {
        Self(text.encode_utf16().count())
    }

    fn unit(&self, place: u32) -> usize {
        self.0.min(place as usize)
    }

    fn push(&self, rows: &mut Builder, start: usize, length: usize) {
        let (from, to) = (start.min(self.0), (start + length).min(self.0));
        rows.number(from as u32);
        rows.number((to - from) as u32);
    }
}

/// The evaluator of a formula's parts: one recorded calculation, and a way to work out a text.
struct Recorded<'a> {
    pass: Option<RecordedNodes>,
    evaluate: &'a mut dyn FnMut(&str) -> Result<CalcValue, String>,
    last: Option<CalcValue>,
}

impl PartEvaluator for Recorded<'_> {
    fn calculate(&mut self, text: &str) -> Result<CalcValue, String> {
        let value = (self.evaluate)(text)?;
        self.last = Some(value.clone());
        Ok(value)
    }
    fn profile(&self) -> Option<FormatProfile> {
        None
    }
    fn trace_pass(&mut self, _: &str) -> Option<Result<RecordedNodes, String>> {
        self.pass.take().map(Ok)
    }
}

/// The rows of `dna_formula_steps` for one recorded calculation of `text`.
pub fn steps(text: &str, nodes: RecordedNodes) -> Done<Table> {
    let kept = nodes.clone();
    let mut none = |_: &str| Err(String::new());
    let trace = parts::trace(
        &mut Recorded {
            pass: Some(nodes),
            evaluate: &mut none,
            last: None,
        },
        text,
    );
    let places = Places::of(text);
    let mut rows = Builder::default();
    for step in trace.steps {
        places.push(&mut rows, step.start, step.len);
        rows.number(step.depth as u32);
        let ran = kept.nodes.iter().find(|node| {
            node.span.start == step.start && node.span.len == step.len && node.value.is_some()
        });
        match ran
            .and_then(|node| node.value.as_ref())
            .filter(|_| !step.skipped)
        {
            Some(value) => rows
                .push(value, 0)
                .map_err(|why| Fault(NOT_MODELLED, why))?,
            None => rows.add(MISSING, 0, Payload { integer: 0 }),
        }
    }
    Ok(rows.list(4))
}

/// The value of the part of `text` at `start`, a place in code units.
pub fn part(
    text: &str,
    start: u32,
    length: u32,
    evaluate: &mut dyn FnMut(&str) -> Result<CalcValue, String>,
) -> Done<Table> {
    let places = Places::of(text);
    let (from, to) = (
        places.unit(start),
        places.unit(start.saturating_add(length)),
    );
    let mut evaluator = Recorded {
        pass: None,
        evaluate,
        last: None,
    };
    let done = parts::evaluate_part(&mut evaluator, text, from, to - from);
    // The words of a part need its value written as formula text, which a value such as a long array may not have.
    match evaluator.last {
        Some(value) => Builder::of(&value).map_err(|why| Fault(NOT_MODELLED, why)),
        None => Err(refused(
            done.err().unwrap_or_else(|| "the part has no value".into()),
        )),
    }
}

impl Formula {
    fn value(&self) -> Done<CalcValue> {
        Ok(self.run()?.value)
    }

    /// Calculate the formula, and keep how it went.
    fn run(&self) -> Done<Ran> {
        self.last.take();
        let mut session = self.session.borrow_mut();
        session::wind(self.engine(), &mut session);
        let text = session.formula().to_owned();
        let (calculation, nodes) = session.calculate_text_traced(&text);
        let value = answer(&session, &calculation)?;
        let mut seen = Vec::new();
        for read in &calculation.reads {
            if !seen.contains(&read.area) {
                seen.push(read.area);
            }
        }
        let reads = seen.iter().map(|area| display::area(&*session, *area)).collect();
        let ran = Ran { value, nodes: nodes.unwrap_or_default(), reads };
        self.last.replace(Some(ran.clone()));
        Ok(ran)
    }

    /// The calculation of the last value, or one made now when there is none since the formula or a cell changed. Another
    /// one could give another value: RAND and the program's functions may answer anew each time.
    fn ran(&self) -> Done<Ran> {
        let last = self.last.borrow().clone();
        last.map_or_else(|| self.run(), Ok)
    }

    fn engine(&self) -> &Engine {
        // SAFETY: the engine owns its formulas.
        unsafe { &*self.engine }
    }

    fn shown(&self, format: &str) -> Done<Table> {
        let value = self.value()?;
        let engine = self.engine();
        let profile = FormatProfile::for_culture(&engine.locale).expect("the engine checked it");
        let dates = if engine.date_1904 {
            DateSystem::System1904
        } else {
            DateSystem::System1900
        };
        let one = |value: &CalcValue| -> Done<CalcValue> {
            let shown = formatted_text(value, &profile, format, dates)
                .map_err(|why| Fault(NOT_MODELLED, why))?;
            Ok(CalcValue::text(ExcelText::from_utf16_code_units(
                shown.encode_utf16().collect(),
            )))
        };
        let shown = match value.as_array() {
            Some(array) => {
                let cells = array.iter_row_major().map(one).collect::<Done<Vec<_>>>()?;
                CalcValue::array(
                    CalcArray::new(array.shape(), cells).expect("the shape is the same"),
                )
            }
            None => one(&value)?,
        };
        Builder::of(&shown).map_err(refused)
    }

    fn problems(&self) -> Table {
        let mut session = self.session.borrow_mut();
        session::wind(self.engine(), &mut session);
        let calculation = session.calculate();
        let places = Places::of(session.formula());
        let mut rows = Builder::default();
        for problem in calculation.diagnostics {
            let (start, length) = match &problem {
                Diagnostic::Syntax(syntax) => (syntax.span.start, syntax.span.len),
                Diagnostic::Compile(error) => (error.span().start, error.span().len),
                _ => (0, usize::MAX / 2),
            };
            places.push(&mut rows, start, length);
            let words = match &problem {
                Diagnostic::Syntax(syntax) => syntax.message.clone(),
                other => display::diagnostic(&session, other),
            };
            rows.text(&words);
        }
        rows.list(3)
    }

    fn set(&self, address: &str, cells: &[Value]) -> Done<()> {
        self.last.take();
        let mut session = self.session.borrow_mut();
        let bare = address
            .rsplit_once('!')
            .map(|(sheet, _)| sheet.trim_start_matches('=').to_owned());
        if let Some(sheet) = bare {
            let name = sheet
                .strip_prefix('\'')
                .and_then(|name| name.strip_suffix('\''))
                .map(|name| name.replace("''", "'"));
            let name = name.unwrap_or(sheet);
            if !session
                .sheets()
                .any(|(other, _)| other.to_lowercase() == name.to_lowercase())
            {
                session
                    .add_sheet(&name)
                    .map_err(|why| bad(display::sheet_error(&why)))?;
            }
        }
        let (first, last) = match address.rsplit_once(':') {
            Some((first, last)) => {
                let sheet = first
                    .rsplit_once('!')
                    .map_or(String::new(), |(sheet, _)| format!("{sheet}!"));
                (first.to_owned(), format!("{sheet}{last}"))
            }
            None => (address.to_owned(), address.to_owned()),
        };
        let cell = |session: &Session, address: &str| {
            session
                .cell(address)
                .map_err(|why| bad(display::input_error(session, &why)))
        };
        let (first, last) = (cell(&session, &first)?, cell(&session, &last)?);
        let shape = (
            last.row().checked_sub(first.row()),
            last.column().checked_sub(first.column()),
        );
        let (Some(rows), Some(columns)) = shape else {
            return Err(bad(format!("{address:?} does not begin at its first cell")));
        };
        let (rows, columns) = (rows + 1, columns + 1);
        let cells = fitting(address, (rows, columns), cells)?;
        session::set(&mut session, self.engine().date_1904, first, columns, cells)
    }
}

/// The values for the cells of `address`, which has this many rows and columns. A single array says itself how many it has,
/// and those must be the same.
pub fn fitting<'a>(address: &str, (rows, columns): (u32, u32), cells: &'a [Value]) -> Done<&'a [Value]> {
    if let [one] = cells && matches!(one.kind, ARRAY | RANGE) {
        // SAFETY: the caller of the C function vouches for its values.
        let (table, cells) = unsafe { one.table() }.map_err(bad)?;
        return if (table.rows, table.columns) == (rows, columns) {
            Ok(cells)
        } else {
            Err(bad(format!(
                "{address} has {rows} rows of {columns} cells, and {} rows of {} values were given",
                table.rows, table.columns
            )))
        };
    }
    if u64::from(rows) * u64::from(columns) != cells.len() as u64 {
        return Err(bad(format!("{address} has {rows} rows of {columns} cells, and {} values were given", cells.len())));
    }
    Ok(cells)
}

unsafe fn on_formula(formula: *const Formula, call: impl FnOnce(&Formula) -> Done<()>) -> i32 {
    let Some(formula) = (unsafe { formula.as_ref() }) else {
        return functions::BAD_ARGUMENT;
    };
    unsafe { on(formula.engine, |_| call(formula)) }
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn dna_formula_new(
    engine: *mut Engine,
    formula: *const u16,
    made: *mut *mut Formula,
) -> i32 {
    unsafe {
        on(engine, |owner| {
            if made.is_null() {
                return Err(bad("there is no place for the formula"));
            }
            let mut session = session::session(owner);
            // Out of the way of the cells that the program sets.
            session
                .set_formula_cell("XFD1048576")
                .expect("it is a cell");
            session.set_formula(&text(formula)?);
            let new = Box::new(Formula {
                engine,
                session: RefCell::new(session),
                last: Default::default(),
            });
            let at = &*new as *const Formula as usize;
            owner
                .part(|| Ok(Formulas::default()))?
                .0
                .borrow_mut()
                .insert(at, new);
            *made = at as *mut Formula;
            Ok(())
        })
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn dna_formula_free(formula: *mut Formula) {
    if formula.is_null() {
        return;
    }
    // No reference to the formula, for it goes while the call still runs.
    unsafe {
        let engine = (&raw const (*formula).engine).read();
        on(engine, |engine| {
            let formulas = engine.part(|| Ok(Formulas::default()))?;
            let gone = {
                let mut formulas = formulas.0.borrow_mut();
                let at = formula as usize;
                // A function of the program that this formula calls cannot free it.
                if formulas.get(&at).is_some_and(|formula| formula.session.try_borrow_mut().is_err()) {
                    return Err(bad("the formula is calculating"));
                }
                formulas.remove(&at)
            };
            drop(gone);
            Ok(())
        });
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn dna_formula_text(formula: *mut Formula, new: *const u16) -> i32 {
    unsafe {
        on_formula(formula, |formula| {
            formula.last.take();
            formula.session.borrow_mut().set_formula(&text(new)?);
            Ok(())
        })
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn dna_formula_place(formula: *mut Formula, address: *const u16) -> i32 {
    unsafe {
        on_formula(formula, |formula| {
            formula.last.take();
            let mut session = formula.session.borrow_mut();
            let done = session.set_formula_cell(&text(address)?);
            done.map(|_| ())
                .map_err(|why| bad(display::input_error(&session, &why)))
        })
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn dna_formula_set(
    formula: *mut Formula,
    address: *const u16,
    cells: *const Value,
    count: u32,
) -> i32 {
    unsafe {
        on_formula(formula, |formula| {
            formula.set(&text(address)?, values(cells, count)?)
        })
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn dna_formula_name(
    formula: *mut Formula,
    name: *const u16,
    meaning: *const u16,
) -> i32 {
    unsafe {
        on_formula(formula, |formula| {
            formula.last.take();
            let mut session = formula.session.borrow_mut();
            let name = text(name)?;
            if session.cell(&name).is_ok() {
                return Err(bad(format!("{name} is the address of a cell, so a formula takes it for that cell and not for a name")));
            }
            session.define_name(&name, &text(meaning)?);
            Ok(())
        })
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn dna_formula_value(
    formula: *mut Formula,
    answer: *mut *const Table,
) -> i32 {
    unsafe {
        on_formula(formula, |formula| {
            give(
                answer,
                Builder::of(&formula.value()?).map_err(|why| Fault(NOT_MODELLED, why))?,
            )
        })
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn dna_formula_shown(
    formula: *mut Formula,
    format: *const u16,
    answer: *mut *const Table,
) -> i32 {
    unsafe {
        on_formula(formula, |formula| {
            give(answer, formula.shown(&text(format)?)?)
        })
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn dna_formula_problems(
    formula: *mut Formula,
    answer: *mut *const Table,
) -> i32 {
    unsafe { on_formula(formula, |formula| give(answer, formula.problems())) }
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn dna_formula_steps(
    formula: *mut Formula,
    table: *mut *const Table,
) -> i32 {
    unsafe {
        on_formula(formula, |formula| {
            let ran = formula.ran()?;
            let text = formula.session.borrow().formula().to_owned();
            give(table, steps(&text, ran.nodes)?)
        })
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn dna_formula_part(
    formula: *mut Formula,
    start: u32,
    length: u32,
    table: *mut *const Table,
) -> i32 {
    unsafe {
        on_formula(formula, |formula| {
            let mut session = formula.session.borrow_mut();
            session::wind(formula.engine(), &mut session);
            let text = session.formula().to_owned();
            let mut evaluate = |text: &str| {
                let calculation = session.calculate_text(text);
                answer(&session, &calculation).map_err(|Fault(_, why)| why)
            };
            give(table, part(&text, start, length, &mut evaluate)?)
        })
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn dna_formula_reads(
    formula: *mut Formula,
    table: *mut *const Table,
) -> i32 {
    unsafe {
        on_formula(formula, |formula| {
            let mut rows = Builder::default();
            for area in formula.ran()?.reads {
                rows.text(&area);
            }
            give(table, rows.list(1))
        })
    }
}

fn scope(engine: &Engine) -> assist::Scope {
    assist::Scope {
        functions: session::function_names(engine),
        ..Default::default()
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn dna_complete(
    engine: *mut Engine,
    formula: *const u16,
    caret: u32,
    answer: *mut *const Table,
) -> i32 {
    unsafe {
        on(engine, |engine| {
            let formula = text(formula)?;
            let places = Places::of(&formula);
            let mut rows = Builder::default();
            if let Some(completion) =
                assist::complete_in(&formula, places.unit(caret), &scope(engine))
            {
                for proposal in &completion.proposals {
                    rows.text(proposal.label());
                    rows.text(proposal.kind_name());
                    rows.text(
                        proposal
                            .target
                            .and_then(calc_func::help::description)
                            .unwrap_or_default(),
                    );
                    places.push(&mut rows, completion.replace.start, completion.replace.len);
                }
            }
            give(answer, rows.list(5))
        })
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn dna_call_at(
    engine: *mut Engine,
    formula: *const u16,
    caret: u32,
    answer: *mut *const Table,
) -> i32 {
    unsafe {
        on(engine, |engine| {
            let formula = text(formula)?;
            let places = Places::of(&formula);
            let mut rows = Builder::default();
            if let Some(call) =
                assist::call_in(&parse_formula(&formula), places.unit(caret), &scope(engine))
            {
                rows.text(&call.callee);
                rows.text(
                    &call
                        .target
                        .map(|target| target.signature_help().display)
                        .unwrap_or_default(),
                );
                rows.text(
                    call.target
                        .and_then(calc_func::help::description)
                        .unwrap_or_default(),
                );
                rows.number(call.active_argument as u32);
            }
            give(answer, rows.list(4))
        })
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn dna_highlight(
    engine: *mut Engine,
    formula: *const u16,
    answer: *mut *const Table,
) -> i32 {
    unsafe {
        on(engine, |_| {
            let formula = text(formula)?;
            let places = Places::of(&formula);
            let mut rows = Builder::default();
            for run in assist::highlight(&formula) {
                places.push(&mut rows, run.span.start, run.span.len);
                rows.text(&format!("{:?}", run.role).to_lowercase());
            }
            give(answer, rows.list(3))
        })
    }
}

type Function = unsafe extern "system" fn(*mut c_void, *mut CallContext, *const Value, u32);

/// A function of the embedding program.
struct Callback {
    name: String,
    call: Function,
    user: *mut c_void,
    engine: *const Engine,
}

impl std::fmt::Debug for Callback {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.name)
    }
}

pub struct CallContext {
    answer: Option<CalcValue>,
    engine: *const Engine,
    /// Whether the dates of the workbook that calls count from 1904.
    date_1904: bool,
    /// The texts that dna_convert gave, which last as long as the call.
    texts: RefCell<Vec<Table>>,
}

impl calc_func::UserFunction for Callback {
    fn call(&self, arguments: &[CalcValue]) -> Result<CalcValue, String> {
        // SAFETY: the engine owns its functions.
        self.run(arguments, unsafe { &*self.engine }.date_1904)
    }

    fn call_with_context(&self, arguments: &[CalcValue], context: &mut dyn calc_func::UserFunctionContext) -> Result<CalcValue, String> {
        let arguments = arguments.iter().map(|value| match value.as_reference() {
            Some(reference) => context.argument_values_of(reference),
            None => Ok(value.clone()),
        });
        let arguments = arguments.collect::<Result<Vec<_>, _>>()?;
        match context.environment() {
            Some(environment) => self.run(&arguments, environment.date_system == DateSystem::System1904),
            None => self.call(&arguments),
        }
    }
}

impl Callback {
    fn run(&self, arguments: &[CalcValue], date_1904: bool) -> Result<CalcValue, String> {
        let mut given = Builder::default();
        for argument in arguments {
            given.push(argument, 0)?;
        }
        let given = given.table(1, arguments.len() as u32);
        let mut context = CallContext { answer: None, engine: self.engine, date_1904, texts: Default::default() };
        // SAFETY: the caller of dna_define vouches for the function and its data.
        unsafe { (self.call)(self.user, &mut context, given.at.cells, arguments.len() as u32) };
        Ok(context.answer.unwrap_or_else(value_error))
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn dna_define(
    engine: *mut Engine,
    name: *const u16,
    function: Option<Function>,
    user: *mut c_void,
) -> i32 {
    unsafe {
        on(engine, |engine| {
            let (name, call) = (
                text(name)?,
                function.ok_or_else(|| bad("the function is null"))?,
            );
            session::define(
                engine,
                &name,
                Rc::new(Callback {
                    name: name.clone(),
                    call,
                    user,
                    engine,
                }),
            )
        })
    }
}

#[cfg(target_arch = "wasm32")]
#[link(wasm_import_module = "dnacalc")]
unsafe extern "C" {
    /// The JavaScript function that was defined with the number `user`.
    fn dna_run(user: *mut c_void, call: *mut CallContext, arguments: *const Value, count: u32);
}

/// `dna_define` for JavaScript, whose functions have no address in WebAssembly.
#[cfg(target_arch = "wasm32")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn dna_define_number(
    engine: *mut Engine,
    name: *const u16,
    number: *mut c_void,
) -> i32 {
    unsafe extern "system" fn run(
        user: *mut c_void,
        call: *mut CallContext,
        arguments: *const Value,
        count: u32,
    ) {
        unsafe { dna_run(user, call, arguments, count) };
    }
    unsafe { dna_define(engine, name, Some(run), number) }
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn dna_answer(call: *mut CallContext, value: *const Value) {
    if let (Some(call), Some(value)) = unsafe { (call.as_mut(), value.as_ref()) } {
        call.answer = unsafe { value.calc_from(call.date_1904) }.ok();
    }
}

/// What a parameter of the program's function gets for a value of a cell, by Excel's rules: a text is read as VALUE reads
/// it in the engine's locale, a number becomes a text as `&` makes it, an empty cell is 0 or "". An error and an array are refused.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn dna_convert(call: *const CallContext, given: *const Value, kind: u32, converted: *mut Value) -> i32 {
    let (Some(call), Some(given), Some(converted)) = (unsafe { call.as_ref() }, unsafe { given.as_ref() }, unsafe { converted.as_mut() }) else {
        return functions::BAD_ARGUMENT;
    };
    unsafe {
        on(call.engine, |engine| {
            if kind == u32::from(TEXT) {
                match given.kind {
                    ERROR => return Err(refused("the cell has an error")),
                    ARRAY | RANGE => return Err(refused("one value was expected, and not an array")),
                    _ => {}
                }
                let given = if given.kind == MISSING { Value { kind: EMPTY, ..*given } } else { *given };
                let text = engine.call("CONCAT", &[given])?;
                // SAFETY: the answer of CONCAT is one cell.
                *converted = *text.at.cells;
                call.texts.borrow_mut().push(text);
                return Ok(());
            }
            let number = match given.kind {
                EMPTY | MISSING => 0.0,
                NUMBER => given.payload.number,
                BOOL => given.payload.integer as f64,
                TEXT => {
                    let read = |function: &str| {
                        let answer = engine.call(function, std::slice::from_ref(given)).ok()?;
                        // SAFETY: the answer of these functions is one cell.
                        let cell = &*answer.at.cells;
                        match cell.kind {
                            NUMBER => Some(cell.payload.number),
                            BOOL => Some(cell.payload.integer as f64),
                            _ => None,
                        }
                    };
                    let logical = (kind == u32::from(BOOL)).then(|| read("NOT").map(|not| 1.0 - not)).flatten();
                    logical.or_else(|| read("VALUE")).ok_or_else(|| refused("the text is no number"))?
                }
                ERROR => return Err(refused("the cell has an error")),
                _ => return Err(refused("one value was expected, and not an array")),
            };
            let (kind, payload) = match u16::try_from(kind) {
                Ok(NUMBER) => (NUMBER, Payload { number }),
                Ok(DATE) => (DATE, Payload { number: days(number, call.date_1904) }),
                Ok(BOOL) => (BOOL, Payload { integer: (number != 0.0).into() }),
                _ => return Err(bad("the kind is DNA_NUMBER, DNA_TEXT, DNA_DATE or DNA_BOOL")),
            };
            *converted = Value { kind, state: 0, length: 0, payload };
            Ok(())
        })
    }
}
