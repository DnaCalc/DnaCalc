//! The route over COM, late bound as scripts and Python are: `com:DnaCalc.Application` starts a program by its class,
//! `excel:<window handle>` takes the Excel that owns this window, which the session host of tools/excel-session started.
use crate::library::cells_of;
use crate::run::Program;
use crate::value::Cell;
use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::c_void;
use std::mem::ManuallyDrop;
use std::path::Path;
use windows::Win32::Foundation::{HWND, VARIANT_BOOL};
use windows::Win32::System::Com::{
    CLSCTX_ALL, CLSIDFromProgID, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, DISPATCH_FLAGS, DISPATCH_METHOD,
    DISPATCH_PROPERTYGET, DISPATCH_PROPERTYPUT, DISPPARAMS, EXCEPINFO, IDispatch, SAFEARRAY, SAFEARRAYBOUND,
};
use windows::Win32::System::Ole::{
    DISPID_PROPERTYPUT, SafeArrayAccessData, SafeArrayCreate, SafeArrayGetDim, SafeArrayGetLBound, SafeArrayGetUBound, SafeArrayUnaccessData,
};
use windows::Win32::System::Variant::{
    VARENUM, VARIANT, VARIANT_0, VARIANT_0_0, VARIANT_0_0_0, VT_ARRAY, VT_BOOL, VT_BSTR, VT_DATE, VT_EMPTY, VT_ERROR, VT_I2, VT_I4, VT_R8, VT_VARIANT,
};
use windows::Win32::UI::Accessibility::AccessibleObjectFromWindow;
use windows::Win32::UI::WindowsAndMessaging::{FindWindowExW, OBJID_NATIVEOM};
use windows::core::{BSTR, GUID, HSTRING, Interface, PCWSTR, w};

const ENGLISH: u32 = 0x409;
/// Excel's error in a COM value is 0x800A0000 and the error's number.
const CELL_ERROR: i32 = 0x800A_0000_u32 as i32;
/// RPC_E_CALL_REJECTED and RPC_E_SERVERCALL_RETRYLATER: the program is busy, ask again.
const BUSY: [i32; 2] = [0x8001_0001_u32 as i32, 0x8001_010A_u32 as i32];

fn fault(what: &str) -> impl FnOnce(windows::core::Error) -> String + '_ {
    move |why| format!("{what}: {why}")
}

fn raw(kind: VARENUM, value: VARIANT_0_0_0) -> VARIANT {
    let inner = VARIANT_0_0 { vt: kind, wReserved1: 0, wReserved2: 0, wReserved3: 0, Anonymous: value };
    VARIANT { Anonymous: VARIANT_0 { Anonymous: ManuallyDrop::new(inner) } }
}

pub fn given(cell: &Cell) -> VARIANT {
    match cell {
        Cell::Empty => VARIANT::default(),
        Cell::Number(number) => VARIANT::from(*number),
        Cell::Text(text) => VARIANT::from(BSTR::from(text.as_str())),
        Cell::Logical(yes) => VARIANT::from(*yes),
        Cell::Error(number) => raw(VT_ERROR, VARIANT_0_0_0 { scode: CELL_ERROR + number }),
    }
}

pub fn cell(value: &VARIANT) -> Result<Cell, String> {
    // SAFETY: the type says which member of the union holds.
    unsafe {
        let inner = &value.Anonymous.Anonymous;
        Ok(match inner.vt {
            VT_EMPTY => Cell::Empty,
            VT_R8 => Cell::Number(inner.Anonymous.dblVal),
            VT_DATE => Cell::Number(inner.Anonymous.date),
            VT_I2 => Cell::Number(inner.Anonymous.iVal.into()),
            VT_I4 => Cell::Number(inner.Anonymous.lVal.into()),
            VT_BOOL => Cell::Logical(inner.Anonymous.boolVal != VARIANT_BOOL(0)),
            VT_ERROR => Cell::Error(inner.Anonymous.scode - CELL_ERROR),
            VT_BSTR => Cell::Text(inner.Anonymous.bstrVal.to_string()),
            kind => return Err(format!("a cell's value has the type {}", kind.0)),
        })
    }
}

/// Rows of cells as a two-dimensional array of VARIANT, which COM keeps column by column.
pub fn block(rows: u32, columns: u32, cells: &[Cell]) -> Result<VARIANT, String> {
    let bounds = [SAFEARRAYBOUND { cElements: rows, lLbound: 1 }, SAFEARRAYBOUND { cElements: columns, lLbound: 1 }];
    // SAFETY: the array is made here with room for rows * columns values, all of which are written before it is given away.
    unsafe {
        let array = SafeArrayCreate(VT_VARIANT, 2, bounds.as_ptr());
        if array.is_null() {
            return Err("there is no memory for the array".to_owned());
        }
        let mut data: *mut c_void = std::ptr::null_mut();
        SafeArrayAccessData(array, &mut data).map_err(fault("the array"))?;
        let data = data.cast::<VARIANT>();
        for (at, held) in cells.iter().enumerate() {
            let (row, column) = (at / columns as usize, at % columns as usize);
            data.add(column * rows as usize + row).write(given(held));
        }
        SafeArrayUnaccessData(array).map_err(fault("the array"))?;
        Ok(raw(VARENUM(VT_ARRAY.0 | VT_VARIANT.0), VARIANT_0_0_0 { parray: array }))
    }
}

fn unblock(array: *mut SAFEARRAY) -> Result<Vec<Cell>, String> {
    // SAFETY: the array came from the program as an array of VARIANT and is only read.
    unsafe {
        if SafeArrayGetDim(array) != 2 {
            return Err("the array that was read has not two dimensions".to_owned());
        }
        let length = |dimension| -> Result<usize, String> {
            let (low, high) = (SafeArrayGetLBound(array, dimension), SafeArrayGetUBound(array, dimension));
            Ok((high.map_err(fault("the array"))? - low.map_err(fault("the array"))? + 1) as usize)
        };
        let (rows, columns) = (length(1)?, length(2)?);
        let mut data: *mut c_void = std::ptr::null_mut();
        SafeArrayAccessData(array, &mut data).map_err(fault("the array"))?;
        let held = std::slice::from_raw_parts(data.cast::<VARIANT>(), rows * columns);
        let cells = (0..rows * columns).map(|at| cell(&held[at % columns * rows + at / columns])).collect();
        SafeArrayUnaccessData(array).map_err(fault("the array"))?;
        cells
    }
}

pub struct Client {
    application: IDispatch,
    /// The numbers of members, by the kind of object, as a program that calls in a loop keeps them.
    members: RefCell<HashMap<(&'static str, String), i32>>,
    sheets: Vec<(String, IDispatch)>,
    book: Option<IDispatch>,
    /// We started the program, so we end it.
    ours: bool,
}

impl Client {
    fn new(application: IDispatch, ours: bool) -> Client {
        Client { application, members: RefCell::default(), sheets: Vec::new(), book: None, ours }
    }

    pub fn start(class: &str) -> Result<Client, String> {
        // SAFETY: the apartment stays for the life of the process.
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().map_err(fault("COM"))?;
            let id = CLSIDFromProgID(&HSTRING::from(class)).map_err(fault(class))?;
            Ok(Client::new(CoCreateInstance(&id, None, CLSCTX_ALL).map_err(fault(class))?, true))
        }
    }

    /// The program whose workbook window, of the class EXCEL7, this is.
    pub fn of_workbook_window(sheet: HWND) -> Result<Client, String> {
        // SAFETY: the object is asked for as IDispatch.
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let mut found: *mut c_void = std::ptr::null_mut();
            AccessibleObjectFromWindow(sheet, OBJID_NATIVEOM.0 as u32, &IDispatch::IID, &mut found).map_err(fault("the object model"))?;
            let client = Client::new(IDispatch::from_raw(found), false);
            let application = client.ask("Window", &client.application, "Application", DISPATCH_PROPERTYGET, vec![])?;
            Ok(Client::new(object(&application)?, false))
        }
    }

    pub fn application(&self) -> &IDispatch {
        &self.application
    }

    /// The Excel of this main window. It needs an open workbook, whose window has the object model.
    pub fn owned(window: isize) -> Result<Client, String> {
        // SAFETY: the windows are looked up by name inside the given one; the object is asked for as IDispatch.
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().map_err(fault("COM"))?;
            let desk = FindWindowExW(Some(HWND(window as *mut c_void)), None, w!("XLDESK"), PCWSTR::null()).map_err(fault("Excel's desk"))?;
            let sheet = FindWindowExW(Some(desk), None, w!("EXCEL7"), PCWSTR::null()).map_err(fault("a workbook's window"))?;
            Client::of_workbook_window(sheet)
        }
    }

    fn ask(&self, kind: &'static str, on: &IDispatch, name: &str, how: DISPATCH_FLAGS, mut arguments: Vec<VARIANT>) -> Result<VARIANT, String> {
        let key = (kind, name.to_owned());
        let known = self.members.borrow().get(&key).copied();
        let id = match known {
            Some(id) => id,
            None => {
                let (wide, mut id) = (HSTRING::from(name), 0);
                // SAFETY: one name and the place for its number.
                unsafe { on.GetIDsOfNames(&GUID::zeroed(), &PCWSTR(wide.as_ptr()), 1, ENGLISH, &mut id) }.map_err(fault(name))?;
                self.members.borrow_mut().insert(key, id);
                id
            }
        };
        arguments.reverse();
        let mut named = DISPID_PROPERTYPUT;
        let put = how == DISPATCH_PROPERTYPUT;
        let parameters = DISPPARAMS {
            rgvarg: arguments.as_mut_ptr(),
            rgdispidNamedArgs: if put { &mut named } else { std::ptr::null_mut() },
            cArgs: arguments.len() as u32,
            cNamedArgs: u32::from(put),
        };
        loop {
            let (mut result, mut exception) = (VARIANT::default(), EXCEPINFO::default());
            // SAFETY: the arguments, the answer and the exception are there for the call.
            let done = unsafe {
                on.Invoke(id, &GUID::zeroed(), ENGLISH, how, &parameters, Some(&mut result), Some(&mut exception), None)
            };
            match done {
                Ok(()) => return Ok(result),
                Err(why) if BUSY.contains(&why.code().0) => std::thread::yield_now(),
                Err(why) => return Err(format!("{name}: {why} {}", *exception.bstrDescription)),
            }
        }
    }

    /// Reads a property or calls a method; `kind` names the class of `on`.
    pub fn get(&self, kind: &'static str, on: &IDispatch, name: &str, arguments: Vec<VARIANT>) -> Result<VARIANT, String> {
        self.ask(kind, on, name, DISPATCH_FLAGS(DISPATCH_PROPERTYGET.0 | DISPATCH_METHOD.0), arguments)
    }

    pub fn put(&self, kind: &'static str, on: &IDispatch, name: &str, value: VARIANT) -> Result<(), String> {
        self.ask(kind, on, name, DISPATCH_PROPERTYPUT, vec![value]).map(drop)
    }

    fn range(&mut self, sheet: &str, area: [u32; 4]) -> Result<IDispatch, String> {
        if !self.sheets.iter().any(|(held, _)| held == sheet) {
            let book = self.book.as_ref().ok_or("no workbook is open")?;
            let found = object(&self.get("Workbook", book, "Worksheets", vec![VARIANT::from(BSTR::from(sheet))])?)?;
            self.sheets.push((sheet.to_owned(), found));
        }
        let (_, on) = self.sheets.iter().find(|(held, _)| held == sheet).expect("it was just put there");
        object(&self.get("Worksheet", on, "Range", vec![VARIANT::from(BSTR::from(cells_of(area)))])?)
    }
}

pub fn object(value: &VARIANT) -> Result<IDispatch, String> {
    IDispatch::try_from(value).map_err(fault("an object was expected"))
}

impl Program for Client {
    fn about(&self) -> String {
        let text = |name| match self.get("Application", &self.application, name, vec![]).ok().and_then(|value| cell(&value).ok()) {
            Some(Cell::Text(text)) => text,
            Some(Cell::Number(number)) => number.to_string(),
            _ => "?".to_owned(),
        };
        format!("{} {} build {}", text("Name"), text("Version"), text("Build"))
    }

    fn addin(&mut self, path: &Path) -> Result<(), String> {
        let file = VARIANT::from(BSTR::from(&*path.to_string_lossy()));
        match cell(&self.get("Application", &self.application, "RegisterXLL", vec![file])?)? {
            Cell::Logical(true) => Ok(()),
            other => Err(format!("{} was not loaded: {other:?}", path.display())),
        }
    }

    fn open(&mut self, path: &Path) -> Result<(), String> {
        let books = object(&self.get("Application", &self.application, "Workbooks", vec![])?)?;
        let arguments = vec![VARIANT::from(BSTR::from(&*path.to_string_lossy())), VARIANT::from(0i32), VARIANT::from(true)];
        self.book = Some(object(&self.get("Workbooks", &books, "Open", arguments)?)?);
        Ok(())
    }

    fn write(&mut self, sheet: &str, area: [u32; 4], cells: &[Cell]) -> Result<(), String> {
        let range = self.range(sheet, area)?;
        let value = match cells {
            [one] => given(one),
            _ => block(area[2] - area[0] + 1, area[3] - area[1] + 1, cells)?,
        };
        self.put("Range", &range, "Value2", value)
    }

    fn enter(&mut self, sheet: &str, area: [u32; 4], text: &str) -> Result<(), String> {
        let range = self.range(sheet, area)?;
        self.put("Range", &range, "Formula2", VARIANT::from(BSTR::from(text)))
    }

    fn read(&mut self, sheet: &str, area: [u32; 4]) -> Result<Vec<Cell>, String> {
        let range = self.range(sheet, area)?;
        let value = self.get("Range", &range, "Value2", vec![])?;
        // SAFETY: the type says which member of the union holds.
        unsafe {
            let inner = &value.Anonymous.Anonymous;
            if inner.vt.0 & VT_ARRAY.0 == 0 { Ok(vec![cell(&value)?]) } else { unblock(inner.Anonymous.parray) }
        }
    }

    fn calculate(&mut self, everything: bool) -> Result<(), String> {
        let name = if everything { "CalculateFull" } else { "Calculate" };
        self.ask("Application", &self.application, name, DISPATCH_METHOD, vec![]).map(drop)
    }

    fn run(&mut self, name: &str) -> Result<(), String> {
        self.ask("Application", &self.application, "Run", DISPATCH_METHOD, vec![VARIANT::from(BSTR::from(name))]).map(drop)
    }

    fn setting(&mut self, name: &str, value: &Cell) -> Result<(), String> {
        let value = match value {
            Cell::Number(number) => VARIANT::from(*number as i32),
            other => given(other),
        };
        self.put("Application", &self.application, name, value)
    }

    fn threads(&mut self, threads: u32) -> Result<(), String> {
        let calculation = object(&self.get("Application", &self.application, "MultiThreadedCalculation", vec![])?)?;
        self.put("MultiThreadedCalculation", &calculation, "Enabled", VARIANT::from(threads > 1))?;
        if threads > 1 {
            self.put("MultiThreadedCalculation", &calculation, "ThreadCount", VARIANT::from(threads as i32))?;
        }
        Ok(())
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        self.sheets.clear();
        if let Some(book) = self.book.take() {
            // -4105: calculation goes back to automatic, which the setup of a case may have changed.
            let _ = self.setting("Calculation", &Cell::Number(-4105.0));
            let _ = self.setting("EnableEvents", &Cell::Logical(true));
            let _ = self.ask("Workbook", &book, "Close", DISPATCH_METHOD, vec![VARIANT::from(false)]);
        }
        if self.ours {
            let _ = self.ask("Application", &self.application, "Quit", DISPATCH_METHOD, vec![]);
        }
    }
}
