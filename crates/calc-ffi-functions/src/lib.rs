//! Excel's worksheet functions as a C library, `include/dnacalc_functions.h`: the engine all three libraries share, and
//! calls by name. It stands on CalcFunc alone, with no formulas and no cells but those given to a call ([`direct`]).
#![cfg(not(target_arch = "wasm32"))]
#![allow(clippy::missing_safety_doc)]

mod direct;
pub mod value;

use calc_func::locale::{CalcEnvironment, DateSystem, FormatProfile};
use calc_func::{FunctionFault, Notation, RandomSource};
use calc_value::{CalcValue, WorksheetErrorCode};
use direct::Cells;
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::ffi::{CStr, CString, c_char, c_void};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;
use std::thread::ThreadId;
use value::{ARRAY, Builder, EMPTY, RANGE, Table, Value};

pub const OK: i32 = 0;
pub const BAD_ARGUMENT: i32 = 1;
pub const REFUSED: i32 = 2;
pub const NOT_MODELLED: i32 = 3;
pub const WRONG_THREAD: i32 = 4;
pub const FAILED: i32 = 5;

/// Why a call did not succeed: its status and the words of `dna_last_error`.
pub struct Fault(pub i32, pub String);
pub type Done<T> = Result<T, Fault>;

pub fn bad(why: impl Into<String>) -> Fault {
    Fault(BAD_ARGUMENT, why.into())
}
pub fn refused(why: impl ToString) -> Fault {
    Fault(REFUSED, why.to_string())
}

#[repr(C)]
pub struct Settings {
    size: u32,
    date_1904: u32,
    locale: *const c_char,
    now: f64,
    seed: u64,
    utf16: u32,
}

/// The size of the first version's settings, which end with the seed.
const SETTINGS_1: usize = std::mem::offset_of!(Settings, utf16);

/// What a larger library keeps with the engine.
pub trait Part: Any {
    /// The program defined a function.
    fn functions_changed(&self, _: &Engine) -> Done<()> {
        Ok(())
    }
}

pub struct Engine {
    thread: ThreadId,
    pub locale: String,
    pub date_1904: bool,
    /// The fixed date and time, when the program gave one.
    pub now: Option<f64>,
    pub seed: Option<u64>,
    utf16: bool,
    random: Rc<Cell<u64>>,
    parts: RefCell<Vec<Rc<dyn Part>>>,
    error: RefCell<CString>,
}

/// The stream RAND draws from (splitmix64).
pub struct Random(Rc<Cell<u64>>);

impl RandomSource for Random {
    fn next_unit(&mut self) -> f64 {
        let state = self.0.get().wrapping_add(0x9E37_79B9_7F4A_7C15);
        self.0.set(state);
        let mixed = (state ^ (state >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        let mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((mixed ^ (mixed >> 31)) >> 11) as f64 / (1u64 << 53) as f64
    }
}

pub fn system_clock() -> f64 {
    let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    since.map_or(0., |since| since.as_secs_f64()) / 86_400. + 25_569.
}

impl Engine {
    /// The part of this type, which `make` makes at its first use.
    pub fn part<P: Part>(&self, make: impl FnOnce() -> Done<P>) -> Done<Rc<P>> {
        let held = |part: &Rc<dyn Part>| Rc::downcast::<P>(part.clone() as Rc<dyn Any>).ok();
        if let Some(part) = self.parts.borrow().iter().find_map(held) {
            return Ok(part);
        }
        let part = Rc::new(make()?);
        self.parts.borrow_mut().push(part.clone());
        Ok(part)
    }

    pub fn parts(&self) -> Vec<Rc<dyn Part>> {
        self.parts.borrow().clone()
    }

    /// The clock and locale of one calculation.
    pub fn environment(&self) -> CalcEnvironment {
        let epoch = if self.date_1904 { 1462. } else { 0. };
        CalcEnvironment {
            compatibility_version: 1,
            date_system: if self.date_1904 {
                DateSystem::System1904
            } else {
                DateSystem::System1900
            },
            profile: FormatProfile::for_culture(&self.locale),
            now: Some(self.now.unwrap_or_else(|| system_clock() - epoch)),
        }
    }

    /// The stream RAND draws from, which every calculation of the engine goes on with.
    pub fn random(&self) -> Random {
        Random(self.random.clone())
    }

    fn call(&self, function: &str, arguments: &[Value]) -> Done<Table> {
        let name = function.to_ascii_uppercase();
        let target = calc_func::catalogue()
            .resolve_surface(Notation::Call, &name)
            .map_err(|_| bad(format!("there is no worksheet function {function:?}")))?;
        let mut cells = Cells::default();
        let mut given = Vec::with_capacity(arguments.len());
        for (position, argument) in arguments.iter().enumerate() {
            let only_cells = direct::reads_cells(target, position);
            let kind = if argument.kind == ARRAY && (only_cells || has_blanks(argument)?) {
                RANGE
            } else {
                argument.kind
            };
            given.push(match kind {
                EMPTY => cells.add(1, vec![CalcValue::empty()]).expect("one cell"),
                RANGE => {
                    // SAFETY: the caller of dna_call vouches for its arguments.
                    let (table, values) = unsafe { argument.table() }.map_err(bad)?;
                    let values = values
                        .iter()
                        .map(|value| unsafe { value.cell() })
                        .collect::<Result<_, _>>()
                        .map_err(bad)?;
                    cells
                        .add(table.columns, values)
                        .ok_or_else(|| bad("a range is larger than a sheet"))?
                }
                // SAFETY: as above.
                _ => unsafe { argument.calc() }
                    .map_err(|why| bad(format!("argument {}: {why}", position + 1)))?,
            });
        }
        let environment = self.environment();
        let call = direct::Call {
            target,
            cells: &cells,
            environment: &environment,
            random: &mut self.random(),
            asked: 0,
        };
        let value = call
            .run(given)
            .map_err(|fault| why(&name, target, &fault))?;
        Builder::of(&value).map_err(|why| Fault(NOT_MODELLED, why))
    }
}

/// What stopped a function that gave no value.
fn why(name: &str, target: calc_func::FunctionCallTarget<'_>, fault: &FunctionFault) -> Fault {
    match fault {
        FunctionFault::ArityMismatch { supplied, .. } => {
            let (least, most) = (target.arity().min, target.arity().max);
            let takes = if least == most {
                format!("{least}")
            } else {
                format!("{least} to {most}")
            };
            let groups = if target.arity().accepts(*supplied) {
                ", the last of them in whole groups"
            } else {
                ""
            };
            Fault(
                REFUSED,
                format!("{name} takes {takes} arguments{groups}, and {supplied} were given"),
            )
        }
        FunctionFault::ReferenceRequired { index, .. } => Fault(
            REFUSED,
            format!("{name} takes only cells as argument {}", index + 1),
        ),
        FunctionFault::NotHeld { .. } | FunctionFault::Binding { .. } => Fault(
            NOT_MODELLED,
            format!("{name} is not calculated by a call: use a formula"),
        ),
        _ => Fault(
            NOT_MODELLED,
            format!(
                "{name} gives no value for these arguments; it may need a formula or a workbook"
            ),
        ),
    }
}

/// Whether an array has an empty value, which only a cell can hold.
fn has_blanks(array: &Value) -> Done<bool> {
    // SAFETY: the caller of dna_call vouches for its arguments.
    let (_, cells) = unsafe { array.table() }.map_err(bad)?;
    Ok(cells.iter().any(|cell| cell.kind == EMPTY))
}

/// `#VALUE!`, what a function of the program that answers nothing gives.
pub fn value_error() -> CalcValue {
    CalcValue::error(WorksheetErrorCode::Value)
}

pub unsafe fn text<'a>(text: *const c_char) -> Done<&'a str> {
    if text.is_null() {
        return Err(bad("a text is null"));
    }
    unsafe { CStr::from_ptr(text) }
        .to_str()
        .map_err(|_| bad("a text is not UTF-8"))
}

pub unsafe fn values<'a>(values: *const Value, count: u32) -> Done<&'a [Value]> {
    if count == 0 {
        return Ok(&[]);
    }
    if values.is_null() {
        return Err(bad("the values are null"));
    }
    Ok(unsafe { std::slice::from_raw_parts(values, count as usize) })
}

pub unsafe fn give(answer: *mut *const Table, table: Table) -> Done<()> {
    if answer.is_null() {
        return Err(bad("there is no place for the answer"));
    }
    unsafe { *answer = Box::into_raw(Box::new(table)) };
    Ok(())
}

/// Run one call on `engine`: on its own thread, with no panic leaving the library.
pub unsafe fn on(engine: *const Engine, call: impl FnOnce(&Engine) -> Done<()>) -> i32 {
    let Some(engine) = (unsafe { engine.as_ref() }) else {
        return BAD_ARGUMENT;
    };
    if engine.thread != std::thread::current().id() {
        return WRONG_THREAD;
    }
    let before = value::UTF16.replace(engine.utf16);
    let done = catch_unwind(AssertUnwindSafe(|| call(engine)));
    value::UTF16.set(before);
    let done = done.unwrap_or_else(|panic| {
        let why = panic.downcast_ref::<String>().cloned();
        let why = why.or_else(|| panic.downcast_ref::<&str>().map(|why| (*why).to_owned()));
        Err(Fault(
            FAILED,
            format!("a fault in DNA Calc: {}", why.unwrap_or_default()),
        ))
    });
    match done {
        Ok(()) => OK,
        Err(Fault(status, why)) => {
            *engine.error.borrow_mut() =
                CString::new(why.replace('\0', " ")).expect("no zero is left");
            status
        }
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn dna_version() -> u32 {
    1
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn dna_engine_new(
    settings: *const Settings,
    engine: *mut *mut Engine,
) -> i32 {
    if engine.is_null() {
        return BAD_ARGUMENT;
    }
    // A program built for an earlier version gives fewer fields; the others stay zero.
    let mut held = std::mem::MaybeUninit::<Settings>::zeroed();
    let given = if settings.is_null() {
        None
    } else {
        let size = unsafe { (&raw const (*settings).size).read() } as usize;
        if !(SETTINGS_1..=size_of::<Settings>()).contains(&size) {
            return BAD_ARGUMENT;
        }
        unsafe {
            std::ptr::copy_nonoverlapping(settings.cast::<u8>(), held.as_mut_ptr().cast(), size)
        };
        Some(unsafe { held.assume_init_ref() })
    };
    let locale = match given
        .filter(|given| !given.locale.is_null())
        .map(|given| unsafe { text(given.locale) })
    {
        Some(Ok(locale)) => locale,
        Some(Err(_)) => return BAD_ARGUMENT,
        None => "en-US",
    };
    if FormatProfile::for_culture(locale).is_none() {
        return BAD_ARGUMENT;
    }
    let seed = given.map(|given| given.seed).filter(|seed| *seed != 0);
    let made = Engine {
        thread: std::thread::current().id(),
        locale: locale.to_owned(),
        date_1904: given.is_some_and(|given| given.date_1904 != 0),
        now: given.map(|given| given.now).filter(|now| *now != 0.),
        seed,
        utf16: given.is_some_and(|given| given.utf16 != 0),
        random: Rc::new(Cell::new(seed.unwrap_or_else(|| system_clock().to_bits()))),
        parts: Default::default(),
        error: Default::default(),
    };
    unsafe { *engine = Box::into_raw(Box::new(made)) };
    OK
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn dna_engine_free(engine: *mut Engine) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if !engine.is_null() {
            let parts = std::mem::take(&mut *unsafe { &*engine }.parts.borrow_mut());
            drop(parts);
            drop(unsafe { Box::from_raw(engine) });
        }
    }));
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn dna_last_error(engine: *const Engine) -> *const c_char {
    unsafe { engine.as_ref() }.map_or(c"no engine".as_ptr(), |engine| {
        engine.error.borrow().as_ptr()
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn dna_free(answer: *const Table) {
    if !answer.is_null() {
        drop(unsafe { Box::from_raw(answer.cast_mut()) });
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn dna_call(
    engine: *mut Engine,
    function: *const c_char,
    arguments: *const Value,
    count: u32,
    answer: *mut *const Table,
) -> i32 {
    unsafe {
        on(engine, |engine| {
            give(
                answer,
                engine.call(text(function)?, values(arguments, count)?)?,
            )
        })
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn dna_functions(engine: *mut Engine, answer: *mut *const Table) -> i32 {
    unsafe {
        on(engine, |_| {
            let mut rows = Builder::default();
            let catalogue = calc_func::catalogue();
            let named = |name: &str| catalogue.resolve_surface(Notation::Call, name).is_ok();
            for target in catalogue
                .entries()
                .filter(|target| target.notation() == Notation::Call && named(target.spelling()))
            {
                rows.text(target.spelling());
                rows.text(&target.signature_help().display);
                rows.text(calc_func::help::description(target).unwrap_or_default());
                rows.number(target.arity().min as u32);
                rows.number(target.arity().max as u32);
                rows.logical(target.traits().volatile);
                rows.logical(matches!(
                    target.implementation(),
                    calc_func::Implementation::Held | calc_func::Implementation::Binding
                ));
            }
            give(answer, rows.list(7))
        })
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn dna_parameters(
    engine: *mut Engine,
    function: *const c_char,
    answer: *mut *const Table,
) -> i32 {
    unsafe {
        on(engine, |_| {
            let name = text(function)?;
            let target = calc_func::catalogue()
                .resolve_surface(Notation::Call, &name.to_ascii_uppercase())
                .map_err(|_| bad(format!("there is no worksheet function {name:?}")))?;
            let mut rows = Builder::default();
            for (index, parameter) in target.signature_help().parameters.iter().enumerate() {
                rows.text(parameter.name);
                rows.logical(parameter.optional);
                rows.logical(parameter.repeats);
                rows.logical(direct::reads_cells(target, index));
            }
            give(answer, rows.list(4))
        })
    }
}

// For VBA, which reads no memory at an address.

/// Copy `size` bytes. The two places can overlap.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn dna_copy(to: *mut c_void, from: *const c_void, size: usize) {
    if size != 0 {
        unsafe { std::ptr::copy(from.cast::<u8>(), to.cast::<u8>(), size) };
    }
}

/// The length of `dna_last_error` in UTF-16 units, of which up to `size` are copied.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn dna_copy_error(
    engine: *const Engine,
    text: *mut u16,
    size: u32,
) -> u32 {
    let Some(engine) = (unsafe { engine.as_ref() }) else {
        return 0;
    };
    let units: Vec<u16> = engine
        .error
        .borrow()
        .to_string_lossy()
        .encode_utf16()
        .collect();
    unsafe { std::ptr::copy_nonoverlapping(units.as_ptr(), text, units.len().min(size as usize)) };
    units.len() as u32
}
