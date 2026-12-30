//! The two routes through the C library: its own calls for cells (`lib`), and Excel's object model by name (`model`),
//! which is what a COM client asks for, without COM in between.
use crate::case::a1;
use crate::run::Program;
use crate::value::Cell;
use std::ffi::c_void;
use std::path::Path;
use std::ptr::{null, null_mut};

#[repr(C)]
#[derive(Clone, Copy)]
union Payload {
    number: f64,
    integer: i64,
    text: *const u16,
    table: *const Table,
    object: u64,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Value {
    kind: u16,
    state: u16,
    length: u32,
    payload: Payload,
}

#[repr(C)]
struct Table {
    rows: u32,
    columns: u32,
    cells: *const Value,
}

#[repr(C)]
struct Settings {
    size: u32,
    date_1904: u32,
    locale: *const u16,
    now: f64,
    seed: u64,
    processor: u32,
    excel_version: u32,
}

const EMPTY: u16 = 0;
const NUMBER: u16 = 1;
const TEXT: u16 = 2;
const BOOL: u16 = 3;
const ERROR: u16 = 4;
const ARRAY: u16 = 5;
const INTEGER: u16 = 7;
const DATE: u16 = 8;
const OBJECT: u16 = 10;
const OUT_OF_DATE: u16 = 3;
const UNSUPPORTED: u16 = 4;
const FROM_FILE: u16 = 2;
const GET: i32 = 0;
const PUT: i32 = 1;
const CALL: i32 = 2;

macro_rules! library {
    ($($name:ident: fn($($given:ty),*) $(-> $answer:ty)?;)*) => {
        struct Library { $($name: unsafe extern "system" fn($($given),*) $(-> $answer)?,)* }
        impl Library {
            fn load(path: &Path) -> Result<Library, String> {
                let handle = system::open(path)?;
                Ok(Library { $($name: {
                    let at = system::find(handle, concat!(stringify!($name), "\0"))
                        .ok_or_else(|| format!("{} has no {}", path.display(), stringify!($name)))?;
                    // SAFETY: the types are those of dnacalc.h.
                    unsafe { std::mem::transmute::<*mut c_void, unsafe extern "system" fn($($given),*) $(-> $answer)?>(at) }
                },)* })
            }
        }
    };
}

type Engine = *mut c_void;
type Book = *mut c_void;

library! {
    dna_engine_new: fn(*const Settings, *mut Engine) -> i32;
    dna_engine_free: fn(Engine);
    dna_processor: fn(Engine) -> u32;
    dna_last_error: fn(Engine) -> *const u16;
    dna_free: fn(*const Table);
    dna_allow_macros: fn(Engine, u32) -> i32;
    dna_workbook_open: fn(Engine, *const u16, *mut Book) -> i32;
    dna_enter: fn(Book, *const u16, *const u16) -> i32;
    dna_set: fn(Book, *const u16, *const Value, u32) -> i32;
    dna_get: fn(Book, *const u16, *mut *const Table) -> i32;
    dna_calculate: fn(Book, i32) -> i32;
    dna_member: fn(Book, u64, *const u16, i32, *const Value, u32, *mut *const Table) -> i32;
    dna_release: fn(Book, u64);
}

#[cfg(unix)]
mod system {
    use std::ffi::{CStr, CString, c_void};
    use std::os::unix::ffi::OsStrExt;
    use std::path::Path;

    pub fn open(path: &Path) -> Result<*mut c_void, String> {
        let name = CString::new(path.as_os_str().as_bytes()).map_err(|why| why.to_string())?;
        // SAFETY: the name ends at a zero; the library is never closed.
        let handle = unsafe { libc::dlopen(name.as_ptr(), libc::RTLD_NOW) };
        if handle.is_null() {
            // SAFETY: dlerror answers the text of the failure just met.
            return Err(unsafe { CStr::from_ptr(libc::dlerror()) }.to_string_lossy().into_owned());
        }
        Ok(handle)
    }

    pub fn find(handle: *mut c_void, name: &str) -> Option<*mut c_void> {
        // SAFETY: the name ends at a zero.
        let at = unsafe { libc::dlsym(handle, name.as_ptr().cast()) };
        (!at.is_null()).then_some(at)
    }
}

#[cfg(windows)]
mod system {
    use std::ffi::c_void;
    use std::path::Path;
    use windows::Win32::Foundation::HMODULE;
    use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
    use windows::core::{HSTRING, PCSTR};

    pub fn open(path: &Path) -> Result<*mut c_void, String> {
        // SAFETY: the library is never unloaded.
        unsafe { LoadLibraryW(&HSTRING::from(path.as_os_str())) }
            .map(|handle| handle.0)
            .map_err(|why| format!("{}: {why}", path.display()))
    }

    pub fn find(handle: *mut c_void, name: &str) -> Option<*mut c_void> {
        // SAFETY: the name ends at a zero.
        unsafe { GetProcAddress(HMODULE(handle), PCSTR(name.as_ptr())) }.map(|at| at as *mut c_void)
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

fn simple(kind: u16, payload: Payload) -> Value {
    Value { kind, state: 0, length: 0, payload }
}

/// The cells as the library takes them. Texts stay in `texts`, which must outlive the call.
fn given(cells: &[Cell], texts: &mut Vec<Vec<u16>>) -> Vec<Value> {
    cells
        .iter()
        .map(|cell| match cell {
            Cell::Empty => simple(EMPTY, Payload { integer: 0 }),
            Cell::Number(number) => simple(NUMBER, Payload { number: *number }),
            Cell::Logical(yes) => simple(BOOL, Payload { integer: i64::from(*yes) }),
            Cell::Error(number) => simple(ERROR, Payload { integer: i64::from(*number) }),
            Cell::Text(text) => {
                let units = wide(text);
                let value = Value { kind: TEXT, state: 0, length: units.len() as u32 - 1, payload: Payload { text: units.as_ptr() } };
                texts.push(units);
                value
            }
        })
        .collect()
}

/// SAFETY: `table` is an answer of the library that was not freed.
unsafe fn cells(table: *const Table) -> Result<Vec<Cell>, String> {
    let table = unsafe { &*table };
    let held = unsafe { std::slice::from_raw_parts(table.cells, table.rows as usize * table.columns as usize) };
    held.iter()
        .map(|value| {
            match value.state {
                OUT_OF_DATE => return Err("a cell that was read is out of date".to_owned()),
                UNSUPPORTED => return Err("a cell that was read uses something DNA Calc does not have".to_owned()),
                FROM_FILE => return Err("a cell that was read shows the file's saved value".to_owned()),
                _ => {}
            }
            // SAFETY: the kind says which member of the union holds.
            unsafe {
                Ok(match value.kind {
                    EMPTY => Cell::Empty,
                    NUMBER | DATE => Cell::Number(value.payload.number),
                    INTEGER => Cell::Number(value.payload.integer as f64),
                    BOOL => Cell::Logical(value.payload.integer != 0),
                    ERROR => Cell::Error(value.payload.integer as i32),
                    TEXT => Cell::Text(String::from_utf16_lossy(std::slice::from_raw_parts(value.payload.text, value.length as usize))),
                    kind => return Err(format!("a cell's value has the kind {kind}")),
                })
            }
        })
        .collect()
}

pub struct Through {
    library: Library,
    engine: Engine,
    book: Book,
    /// Excel's object model by name, not the library's own calls for cells.
    by_name: bool,
    /// The worksheets asked for so far.
    sheets: Vec<(String, u64)>,
}

impl Through {
    pub fn start(path: &Path, by_name: bool, processor: u32, macros: bool) -> Result<Through, String> {
        let library = Library::load(path)?;
        let settings = Settings { size: size_of::<Settings>() as u32, date_1904: 0, locale: null(), now: 46000.5, seed: 1, processor, excel_version: 0 };
        let mut engine = null_mut();
        // SAFETY: the settings are whole, and the place for the engine is ours.
        let status = unsafe { (library.dna_engine_new)(&settings, &mut engine) };
        if status != 0 {
            return Err(format!("the library makes no engine ({status})"));
        }
        let program = Through { library, engine, book: null_mut(), by_name, sheets: Vec::new() };
        if macros {
            // SAFETY: the engine is there and has no workbook yet.
            program.check(unsafe { (program.library.dna_allow_macros)(engine, 2) })?;
        }
        Ok(program)
    }

    fn check(&self, status: i32) -> Result<(), String> {
        if status == 0 {
            return Ok(());
        }
        // SAFETY: the engine is there; the text ends at a zero.
        let why = unsafe {
            let text = (self.library.dna_last_error)(self.engine);
            let length = (0..).take_while(|at| *text.add(*at) != 0).count();
            String::from_utf16_lossy(std::slice::from_raw_parts(text, length))
        };
        Err(format!("the library refuses ({status}): {why}"))
    }

    /// One member of the object model. An answer that is an object is given by its number.
    fn member(&self, object: u64, name: &str, how: i32, arguments: &[Value]) -> Result<Answer<'_>, String> {
        let name = wide(name);
        let mut table = null();
        // SAFETY: the arguments live for the call.
        self.check(unsafe {
            (self.library.dna_member)(self.book, object, name.as_ptr(), how, arguments.as_ptr(), arguments.len() as u32, &mut table)
        })?;
        Ok(Answer { library: &self.library, table })
    }

    fn sheet(&mut self, name: &str) -> Result<u64, String> {
        if let Some((_, sheet)) = self.sheets.iter().find(|(held, _)| held == name) {
            return Ok(*sheet);
        }
        let mut texts = Vec::new();
        let sheet = self.member(0, "Worksheets", GET, &given(&[Cell::Text(name.to_owned())], &mut texts))?.object()?;
        self.sheets.push((name.to_owned(), sheet));
        Ok(sheet)
    }

    /// Asks for the range, does `with` with it and lets it go, as `sheet.Range("B2").Value2 = x` does.
    fn range<T>(&mut self, sheet: &str, area: [u32; 4], with: impl FnOnce(&Through, u64) -> Result<T, String>) -> Result<T, String> {
        let sheet = self.sheet(sheet)?;
        let mut texts = Vec::new();
        let address = given(&[Cell::Text(cells_of(area))], &mut texts);
        let range = self.member(sheet, "Range", GET, &address)?.object()?;
        let done = with(self, range);
        // SAFETY: the object was not released yet.
        unsafe { (self.library.dna_release)(self.book, range) };
        done
    }
}

struct Answer<'a> {
    library: &'a Library,
    table: *const Table,
}

impl Answer<'_> {
    fn object(&self) -> Result<u64, String> {
        // SAFETY: an answer has at least one cell.
        let value = unsafe { *(*self.table).cells };
        if value.kind != OBJECT {
            return Err("the member answered no object".to_owned());
        }
        // SAFETY: the kind says so.
        Ok(unsafe { value.payload.object })
    }
}

impl Drop for Answer<'_> {
    fn drop(&mut self) {
        // SAFETY: the answer is freed once.
        unsafe { (self.library.dna_free)(self.table) };
    }
}

/// `B2` or `B2:C5`.
pub fn cells_of([top, left, bottom, right]: [u32; 4]) -> String {
    if (top, left) == (bottom, right) { a1(top, left) } else { format!("{}:{}", a1(top, left), a1(bottom, right)) }
}

/// `'My sheet'!B2:C5`, with each apostrophe of the name twice.
fn full(sheet: &str, area: [u32; 4]) -> Vec<u16> {
    wide(&format!("'{}'!{}", sheet.replace('\'', "''"), cells_of(area)))
}

impl Program for Through {
    fn about(&self) -> String {
        // SAFETY: the engine is there.
        let processor = unsafe { (self.library.dna_processor)(self.engine) };
        format!("DNA Calc library, processor {processor}")
    }

    fn addin(&mut self, _: &Path) -> Result<(), String> {
        Err("the C library loads no XLL".to_owned())
    }

    fn open(&mut self, path: &Path) -> Result<(), String> {
        let path = wide(&path.to_string_lossy());
        let mut book = null_mut();
        // SAFETY: the engine is there, and the place for the workbook is ours.
        self.check(unsafe { (self.library.dna_workbook_open)(self.engine, path.as_ptr(), &mut book) })?;
        self.book = book;
        Ok(())
    }

    fn write(&mut self, sheet: &str, area: [u32; 4], cells: &[Cell]) -> Result<(), String> {
        let mut texts = Vec::new();
        let values = given(cells, &mut texts);
        if !self.by_name {
            let address = full(sheet, area);
            // SAFETY: the values and the texts they name live for the call.
            return self.check(unsafe { (self.library.dna_set)(self.book, address.as_ptr(), values.as_ptr(), values.len() as u32) });
        }
        let (rows, columns) = (area[2] - area[0] + 1, area[3] - area[1] + 1);
        self.range(sheet, area, |program, range| {
            let table = Table { rows, columns, cells: values.as_ptr() };
            let given = match values.as_slice() {
                [one] => *one,
                _ => simple(ARRAY, Payload { table: &table }),
            };
            program.member(range, "Value2", PUT, &[given]).map(drop)
        })
    }

    fn enter(&mut self, sheet: &str, area: [u32; 4], text: &str) -> Result<(), String> {
        if !self.by_name {
            let (address, text) = (full(sheet, area), wide(text));
            // SAFETY: both texts end at a zero.
            return self.check(unsafe { (self.library.dna_enter)(self.book, address.as_ptr(), text.as_ptr()) });
        }
        self.range(sheet, area, |program, range| {
            let mut texts = Vec::new();
            program.member(range, "Formula2", PUT, &given(&[Cell::Text(text.to_owned())], &mut texts)).map(drop)
        })
    }

    fn read(&mut self, sheet: &str, area: [u32; 4]) -> Result<Vec<Cell>, String> {
        if self.by_name {
            // SAFETY: the answer is held until its cells are copied.
            return self.range(sheet, area, |program, range| unsafe { cells(program.member(range, "Value2", GET, &[])?.table) });
        }
        let address = full(sheet, area);
        let mut table = null();
        // SAFETY: the address ends at a zero, and the answer is freed after its cells are copied.
        self.check(unsafe { (self.library.dna_get)(self.book, address.as_ptr(), &mut table) })?;
        let answer = Answer { library: &self.library, table };
        unsafe { cells(answer.table) }
    }

    fn calculate(&mut self, everything: bool) -> Result<(), String> {
        if self.by_name {
            return self.member(0, if everything { "CalculateFull" } else { "Calculate" }, CALL, &[]).map(drop);
        }
        // SAFETY: the workbook is open.
        self.check(unsafe { (self.library.dna_calculate)(self.book, i32::from(everything)) })
    }

    fn run(&mut self, name: &str) -> Result<(), String> {
        let mut texts = Vec::new();
        self.member(0, "Run", CALL, &given(&[Cell::Text(name.to_owned())], &mut texts)).map(drop)
    }

    fn setting(&mut self, name: &str, value: &Cell) -> Result<(), String> {
        let mut texts = Vec::new();
        self.member(0, name, PUT, &given(std::slice::from_ref(value), &mut texts)).map(drop)
    }

    fn threads(&mut self, threads: u32) -> Result<(), String> {
        let calculation = self.member(0, "MultiThreadedCalculation", GET, &[])?.object()?;
        let put = |name: &str, value: Value| self.member(calculation, name, PUT, &[value]).map(drop);
        put("Enabled", simple(BOOL, Payload { integer: i64::from(threads > 1) }))?;
        if threads > 1 {
            put("ThreadCount", simple(INTEGER, Payload { integer: i64::from(threads) }))?;
        }
        // SAFETY: the object was not released yet.
        unsafe { (self.library.dna_release)(self.book, calculation) };
        Ok(())
    }
}

impl Drop for Through {
    fn drop(&mut self) {
        // SAFETY: the engine is freed once, with its workbook.
        unsafe { (self.library.dna_engine_free)(self.engine) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A name between quotes has each of its apostrophes twice, as in a formula.
    #[test]
    fn a_full_address_names_the_sheet_of_the_case() {
        let named = |sheet, area| String::from_utf16_lossy(&full(sheet, area)).trim_end_matches('\0').to_owned();
        assert_eq!(named("My sheet", [2, 2, 2, 2]), "'My sheet'!B2");
        assert_eq!(named("O'Brien", [2, 2, 5, 3]), "'O''Brien'!B2:C5");
        assert_eq!(named("Jan ''26", [1, 1, 1, 1]), "'Jan ''''26'!A1");
    }
}
