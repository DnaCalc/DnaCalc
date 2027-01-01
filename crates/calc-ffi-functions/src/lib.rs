//! Excel's worksheet functions as a C library, `include/dnacalc_functions.h`: the engine all three libraries share, and
//! calls by name. It stands on CalcFunc alone, with no formulas and no cells but those given to a call ([`direct`]).
#![allow(clippy::missing_safety_doc)]

mod direct;
mod fpu;
#[cfg(target_arch = "wasm32")]
pub mod page;
pub mod value;

use calc_func::locale::{CalcEnvironment, DateSystem, FormatProfile};
use calc_func::{ExcelVersion, FunctionFault, Notation, Processor, RandomSource};
use calc_value::{CalcValue, NumericMode, WorksheetErrorCode};
use direct::Cells;
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::ffi::{c_char, c_void};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;
use std::thread::ThreadId;
use value::{ARRAY, Builder, EMPTY, MISSING, RANGE, Table, Value};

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

/// Later fields go at the end, with zero for the default: `read_settings` then takes a caller's older or newer struct.
/// Leave no padding at the end, because a caller's padding is not always zero.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Settings {
    pub size: u32,
    pub date_1904: u32,
    pub locale: *const u16,
    pub now: f64,
    pub seed: u64,
    pub processor: u32,
    pub excel_version: u32,
}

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
    /// Whose last bits a calculation has. It never changes, so every formula and workbook of the engine has it.
    pub processor: Processor,
    /// `processor` for the calculations.
    pub numeric: NumericMode,
    /// The version of Excel whose answers a calculation gives. It never changes either.
    pub excel_version: ExcelVersion,
    random: Rc<Cell<u64>>,
    parts: RefCell<Vec<Rc<dyn Part>>>,
    /// The calls that run now, one in another where a function of the program calls back.
    running: Cell<usize>,
    /// In UTF-16 with a zero at its end.
    error: RefCell<Vec<u16>>,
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

/// The local date and time, as Excel's NOW gives it.
#[cfg(unix)]
pub fn system_clock() -> f64 {
    let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    let since = since.unwrap_or_default();
    let seconds = since.as_secs() as libc::time_t;
    let mut local = std::mem::MaybeUninit::<libc::tm>::zeroed();
    let ahead = if unsafe { libc::localtime_r(&seconds, local.as_mut_ptr()) }.is_null() {
        0
    } else {
        unsafe { local.assume_init() }.tm_gmtoff
    };
    (since.as_secs_f64() + ahead as f64) / 86_400. + 25_569.
}

/// The local date and time, as Excel's NOW gives it.
#[cfg(windows)]
pub fn system_clock() -> f64 {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetSystemTimeAsFileTime(time: *mut u64);
        fn FileTimeToLocalFileTime(time: *const u64, local: *mut u64) -> i32;
    }
    let (mut time, mut local) = (0, 0);
    unsafe {
        GetSystemTimeAsFileTime(&mut time);
        if FileTimeToLocalFileTime(&time, &mut local) == 0 {
            local = time;
        }
    }
    // Tenths of microseconds since 1601.
    local as f64 / 864e9 - 109_205.
}

/// The local date and time, as Excel's NOW gives it.
#[cfg(target_arch = "wasm32")]
pub fn system_clock() -> f64 {
    unsafe { page::dna_clock() }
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
            excel_version: self.excel_version,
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

    pub fn call(&self, function: &str, arguments: &[Value]) -> Done<Table> {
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
                        .map(|value| unsafe { value.cell_from(self.date_1904) })
                        .collect::<Result<_, _>>()
                        .map_err(bad)?;
                    cells
                        .add(table.columns, values)
                        .ok_or_else(|| bad("a range is larger than a sheet"))?
                }
                // SAFETY: as above.
                _ => unsafe { argument.calc_from(self.date_1904) }
                    .map_err(|why| bad(format!("argument {}: {why}", position + 1)))?,
            });
        }
        let environment = self.environment();
        let call = direct::Call {
            target,
            cells: &cells,
            environment: &environment,
            numeric: &self.numeric,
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

/// Whether an array has an empty value, or one left out, which only a cell can hold.
fn has_blanks(array: &Value) -> Done<bool> {
    // SAFETY: the caller of dna_call vouches for its arguments.
    let (_, cells) = unsafe { array.table() }.map_err(bad)?;
    Ok(cells.iter().any(|cell| matches!(cell.kind, EMPTY | MISSING)))
}

/// `#VALUE!`, what a function of the program that answers nothing gives.
pub fn value_error() -> CalcValue {
    CalcValue::error(WorksheetErrorCode::Value)
}

/// A name, address, formula or path: UTF-16 up to its zero.
pub unsafe fn text(text: *const u16) -> Done<String> {
    if text.is_null() {
        return Err(bad("a text is null"));
    }
    let units = unsafe { std::slice::from_raw_parts(text, dna_length(text)) };
    String::from_utf16(units).map_err(|_| bad("a text has half of a surrogate pair"))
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

impl Engine {
    /// Whether this call comes from a function of the program that a calculation calls.
    pub fn calculating(&self) -> bool {
        self.running.get() > 1
    }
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
    engine.running.set(engine.running.get() + 1);
    let done = {
        let _host = fpu::HostState::take();
        catch_unwind(AssertUnwindSafe(|| call(engine)))
    };
    engine.running.set(engine.running.get() - 1);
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
            *engine.error.borrow_mut() = value::terminated(&why);
            status
        }
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn dna_version() -> u32 {
    1
}

/// The size of the first version of `dna_settings`. It never changes.
const FIRST_SETTINGS: usize = std::mem::offset_of!(Settings, processor);

/// The settings of a caller that was compiled with this header, an older one or a newer one. Fields the caller does
/// not know are zero. Fields this library does not know must be zero, or something was asked that it cannot do.
unsafe fn read_settings(given: *const Settings) -> Result<Settings, i32> {
    let size = unsafe { (&raw const (*given).size).read() } as usize;
    if !(FIRST_SETTINGS..=4096).contains(&size) {
        return Err(BAD_ARGUMENT);
    }
    let bytes = unsafe { std::slice::from_raw_parts(given.cast::<u8>(), size) };
    if bytes.iter().skip(size_of::<Settings>()).any(|byte| *byte != 0) {
        return Err(REFUSED);
    }
    // All bytes zero is a valid `Settings`: numbers and a null pointer.
    let mut settings = unsafe { std::mem::zeroed::<Settings>() };
    let known = size.min(size_of::<Settings>());
    unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), (&raw mut settings).cast::<u8>(), known) };
    Ok(settings)
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn dna_engine_new(
    settings: *const Settings,
    engine: *mut *mut Engine,
) -> i32 {
    if engine.is_null() {
        return BAD_ARGUMENT;
    }
    #[cfg(target_arch = "wasm32")]
    page::tell_of_faults();
    let given = if settings.is_null() {
        None
    } else {
        match unsafe { read_settings(settings) } {
            Ok(given) => Some(given),
            Err(status) => return status,
        }
    };
    let locale = match given
        .as_ref()
        .filter(|given| !given.locale.is_null())
        .map(|given| unsafe { text(given.locale) })
    {
        Some(Ok(locale)) => locale,
        Some(Err(_)) => return BAD_ARGUMENT,
        None => "en-US".to_owned(),
    };
    if FormatProfile::for_culture(&locale).is_none() {
        return BAD_ARGUMENT;
    }
    let processor = match given.map_or(0, |given| given.processor) {
        0 => Processor::Default,
        1 => Processor::This,
        2 => Processor::Intel,
        3 => Processor::Amd,
        _ => return REFUSED,
    };
    let Ok(numeric) = processor.numeric_mode() else {
        return REFUSED;
    };
    if given.is_some_and(|given| !given.now.is_finite()) {
        return BAD_ARGUMENT;
    }
    let excel_version = match given.map_or(0, |given| given.excel_version) {
        0 => ExcelVersion::NEWEST,
        name => match ExcelVersion::named(name) {
            Some(version) => version,
            None => return REFUSED,
        },
    };
    let seed = given.map(|given| given.seed).filter(|seed| *seed != 0);
    let made = Engine {
        thread: std::thread::current().id(),
        locale,
        date_1904: given.is_some_and(|given| given.date_1904 != 0),
        now: given.map(|given| given.now).filter(|now| *now != 0.),
        seed,
        processor,
        numeric,
        excel_version,
        random: Rc::new(Cell::new(seed.unwrap_or_else(|| system_clock().to_bits()))),
        parts: Default::default(),
        running: Cell::new(0),
        error: RefCell::new(vec![0]),
    };
    unsafe { *engine = Box::into_raw(Box::new(made)) };
    OK
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn dna_engine_free(engine: *mut Engine) -> i32 {
    let freed = catch_unwind(AssertUnwindSafe(|| {
        let Some(held) = (unsafe { engine.as_ref() }) else { return OK };
        // Nothing of the engine may be touched from another thread, nor go while a call runs on it.
        if held.thread != std::thread::current().id() {
            return WRONG_THREAD;
        }
        if held.running.get() > 0 {
            *held.error.borrow_mut() = value::terminated("the engine is calculating");
            return BAD_ARGUMENT;
        }
        let parts = std::mem::take(&mut *held.parts.borrow_mut());
        let _host = fpu::HostState::take();
        drop(parts);
        drop(unsafe { Box::from_raw(engine) });
        OK
    }));
    freed.unwrap_or(FAILED)
}

/// Whose last bits the engine's calculations have: 1, 2 or 3, never 0 for the default; 0 without an engine.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn dna_processor(engine: *const Engine) -> u32 {
    match unsafe { engine.as_ref() }.map(|engine| Processor::in_use(&engine.numeric)) {
        None | Some(Processor::Default) => 0,
        Some(Processor::This) => 1,
        Some(Processor::Intel) => 2,
        Some(Processor::Amd) => 3,
    }
}

/// The version of Excel whose answers the engine gives, 2611 for one; 0 without an engine.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn dna_excel_version(engine: *const Engine) -> u32 {
    unsafe { engine.as_ref() }.map_or(0, |engine| engine.excel_version.name())
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn dna_last_error(engine: *const Engine) -> *const u16 {
    const fn words<const N: usize>(text: &[u8; N]) -> [u16; N] {
        let (mut units, mut at) = ([0; N], 0);
        while at < N {
            units[at] = text[at] as u16;
            at += 1;
        }
        units
    }
    static NO_ENGINE: [u16; 10] = words(b"no engine\0");
    static OTHER_THREAD: [u16; 35] = words(b"the engine belongs to other thread\0");
    match unsafe { engine.as_ref() } {
        None => NO_ENGINE.as_ptr(),
        Some(engine) if engine.thread != std::thread::current().id() => OTHER_THREAD.as_ptr(),
        Some(engine) => engine.error.borrow().as_ptr(),
    }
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
    function: *const u16,
    arguments: *const Value,
    count: u32,
    answer: *mut *const Table,
) -> i32 {
    unsafe {
        on(engine, |engine| {
            give(
                answer,
                engine.call(&text(function)?, values(arguments, count)?)?,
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
    function: *const u16,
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

/// Copy `size` bytes, for VBA, which reads no memory at an address. The two places can overlap.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn dna_copy(to: *mut c_void, from: *const c_void, size: usize) {
    if size != 0 && !to.is_null() && !from.is_null() {
        unsafe { std::ptr::copy(from.cast::<u8>(), to.cast::<u8>(), size) };
    }
}

/// The code units of a text before its zero.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn dna_length(text: *const u16) -> usize {
    if text.is_null() {
        return 0;
    }
    let mut length = 0;
    while unsafe { *text.add(length) } != 0 {
        length += 1;
    }
    length
}

/// Write `made` and a zero to `to`, all or nothing, and say how long it is.
unsafe fn write<T: Copy + Default>(made: &[T], to: *mut T, room: usize, length: *mut usize) -> i32 {
    if let Some(length) = unsafe { length.as_mut() } {
        *length = made.len();
    }
    if room == 0 {
        return OK;
    }
    if to.is_null() {
        return BAD_ARGUMENT;
    }
    if room <= made.len() {
        unsafe { *to = T::default() };
        return BAD_ARGUMENT;
    }
    unsafe {
        std::ptr::copy_nonoverlapping(made.as_ptr(), to, made.len());
        *to.add(made.len()) = T::default();
    }
    OK
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn dna_from_utf8(
    from: *const c_char,
    to: *mut u16,
    room: usize,
    length: *mut usize,
) -> i32 {
    if from.is_null() {
        return BAD_ARGUMENT;
    }
    match unsafe { std::ffi::CStr::from_ptr(from) }.to_str() {
        Ok(text) => {
            let units: Vec<u16> = text.encode_utf16().collect();
            unsafe { write(&units, to, room, length) }
        }
        Err(_) => REFUSED,
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn dna_to_utf8(
    from: *const u16,
    units: usize,
    to: *mut c_char,
    room: usize,
    length: *mut usize,
) -> i32 {
    if from.is_null() && units != 0 || units > isize::MAX as usize / 2 {
        return BAD_ARGUMENT;
    }
    let units = if units == 0 {
        &[]
    } else {
        unsafe { std::slice::from_raw_parts(from, units) }
    };
    match String::from_utf16(units) {
        Ok(text) => unsafe { write(text.as_bytes(), to.cast::<u8>(), room, length) },
        Err(_) => REFUSED,
    }
}
