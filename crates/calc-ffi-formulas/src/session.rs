//! What an engine adds for formulas: the functions the program defined, and sessions with the engine's settings.

use calc_fml::{CallableTable, UserFunction};
use calc_formula_host::{Calculation, Diagnostic, InputError, InputValue, Session, display};
use calc_value::{CalcValue, CellKey, CoreRef};
use dnacalc_functions::value::Value;
use dnacalc_functions::{Done, Engine, FAILED, Fault, NOT_MODELLED, Part, REFUSED, bad, refused};
use std::cell::RefCell;
use std::rc::Rc;

/// The functions of the program, which every formula and workbook of the engine can use.
#[derive(Default)]
struct Defined(RefCell<Vec<(String, Rc<dyn UserFunction>)>>);

impl Part for Defined {}

fn defined(engine: &Engine) -> Rc<Defined> {
    engine
        .part(|| Ok(Defined::default()))
        .ok()
        .expect("it is made without fail")
}

/// An empty session with the engine's settings, whose cells are empty until they are set.
pub fn session(engine: &Engine) -> Session {
    let mut session = Session::new("Sheet1").expect("the name is a sheet name");
    session.leave_other_cells_empty();
    session.set_processor(engine.processor).expect("the engine checked it");
    session.set_random_source(Some(Box::new(engine.random())));
    session.set_user_functions(functions(engine));
    wind(engine, &mut session);
    session
}

/// Set the session's clock and locale.
pub fn wind(engine: &Engine, session: &mut Session) {
    session.set_environment(Some(engine.environment()));
}

pub fn functions(engine: &Engine) -> CallableTable {
    let mut table = CallableTable::new();
    add_functions(engine, &mut table).ok();
    table
}

pub fn add_functions(engine: &Engine, table: &mut CallableTable) -> Done<()> {
    for (name, function) in defined(engine).0.borrow().iter() {
        table.register(name, function.clone()).map_err(refused)?;
    }
    Ok(())
}

pub fn function_names(engine: &Engine) -> Vec<String> {
    defined(engine)
        .0
        .borrow()
        .iter()
        .map(|(name, _)| name.clone())
        .collect()
}

pub fn define(engine: &Engine, name: &str, function: Rc<dyn UserFunction>) -> Done<()> {
    CallableTable::new()
        .register(name, function.clone())
        .map_err(refused)?;
    let built_in = calc_func::catalogue().resolve_surface(calc_func::Notation::Call, &name.to_uppercase());
    if built_in.is_ok() {
        return Err(bad(format!("{name} is a worksheet function of Excel, which a formula would call instead: give yours another name")));
    }
    if engine.calculating() {
        return Err(bad("the engine is calculating"));
    }
    let defined = defined(engine);
    let before = defined.0.borrow().clone();
    {
        let mut functions = defined.0.borrow_mut();
        functions.retain(|(other, _)| !other.eq_ignore_ascii_case(name));
        functions.push((name.to_owned(), function));
    }
    let tell = || engine.parts().iter().try_for_each(|part| part.functions_changed(engine));
    tell().inspect_err(|_| {
        // All of the engine's workbooks have the functions of before, or all the new one.
        *defined.0.borrow_mut() = before;
        let _ = tell();
    })
}

/// Put values in a session's cells, row by row from `first`. Dates count from 1904 if `date_1904`, or from 1900.
pub fn set(session: &mut Session, date_1904: bool, first: CellKey, columns: u32, cells: &[Value]) -> Done<()> {
    for (index, cell) in cells.iter().enumerate() {
        let index = index as u32;
        let at = CellKey::new(
            first.sheet(),
            first.row() + index / columns,
            first.column() + index % columns,
        );
        let at = at.map_err(|_| bad("the cells do not fit on a sheet"))?;
        // SAFETY: the caller of the C function vouches for its values.
        let value = unsafe { cell.cell_from(date_1904) }.map_err(bad)?;
        let input = match value.core_ref() {
            CoreRef::Number(number) => InputValue::number(number),
            CoreRef::Logical(value) => Ok(InputValue::logical(value)),
            CoreRef::Error(code) => Ok(InputValue::error(code)),
            CoreRef::Text(text) => InputValue::excel_text(text.clone()),
            _ => Ok(InputValue::blank()),
        };
        let input = input.map_err(|why: InputError| bad(display::input_error(session, &why)))?;
        if let Err(why) = session.set_input_at(at, input) {
            return Err(bad(display::input_error(session, &why)));
        }
    }
    Ok(())
}

/// The value of a calculation, or the first thing that stopped it.
pub fn answer(session: &Session, calculation: &Calculation) -> Done<CalcValue> {
    if let Some(value) = &calculation.result {
        return Ok(value.clone());
    }
    let Some(first) = calculation.diagnostics.first() else {
        return Err(Fault(FAILED, "no value and no reason".into()));
    };
    let waits = match first {
        Diagnostic::Compile(error) => display::compile_owner(error).is_some(),
        Diagnostic::Eval(fault) => display::eval_owner(fault).is_some(),
        _ => false,
    };
    Err(Fault(
        if waits { NOT_MODELLED } else { REFUSED },
        display::diagnostic(session, first),
    ))
}
