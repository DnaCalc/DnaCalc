//! The entry in the registry by which Excel finds the clock: `DnaCalc.Clock`, for the current user only.
use calc_clock::PROG_ID;
use windows::{
    Win32::{
        Foundation::{ERROR_FILE_NOT_FOUND, HMODULE},
        System::{
            LibraryLoader::{
                GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT, GetModuleFileNameW,
                GetModuleHandleExW,
            },
            Registry::{HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegDeleteTreeW, RegGetValueW, RegSetKeyValueW},
        },
        UI::WindowsAndMessaging::{MB_ICONWARNING, MB_OK, MessageBoxW},
    },
    core::{Error, GUID, HSTRING, PCWSTR, Result, h},
};

/// The class of the clock. It belongs to this add-in alone and never changes.
pub(crate) const CLASS: GUID = GUID::from_u128(0x0b9d3f3a_6c1e_4f57_9d5a_7f2c41c8e6d2);

fn program_key() -> String {
    format!("Software\\Classes\\{PROG_ID}")
}

fn class_key() -> String {
    format!("Software\\Classes\\CLSID\\{{{CLASS:?}}}")
}

/// Where this file is.
fn path() -> Result<HSTRING> {
    let mut module = HMODULE::default();
    // SAFETY: the address is in this module, and the call keeps no reference to it.
    unsafe {
        GetModuleHandleExW(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
            PCWSTR(path as *const () as *const u16),
            &mut module,
        )?;
    }
    let mut name = vec![0; 32_768];
    // SAFETY: the buffer is as long as the call is told.
    let length = unsafe { GetModuleFileNameW(Some(module), &mut name) } as usize;
    if length == 0 { Err(Error::from_win32()) } else { Ok(HSTRING::from_wide(&name[..length])) }
}

fn set(key: &str, name: Option<&HSTRING>, text: &HSTRING) -> Result<()> {
    let mut units = text.to_vec();
    units.push(0);
    let name = name.map_or(PCWSTR::null(), |name| PCWSTR(name.as_ptr()));
    // SAFETY: the text ends with a zero and its length in bytes counts it.
    unsafe {
        RegSetKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(key), name, REG_SZ.0, Some(units.as_ptr().cast()), units.len() as u32 * 2)
    }
    .ok()
}

fn get(key: &str) -> Option<HSTRING> {
    let mut units = vec![0u16; 32_768];
    let mut bytes = units.len() as u32 * 2;
    // SAFETY: the buffer is as long as the call is told, and the answer ends with a zero.
    unsafe {
        RegGetValueW(HKEY_CURRENT_USER, &HSTRING::from(key), PCWSTR::null(), RRF_RT_REG_SZ, None, Some(units.as_mut_ptr().cast()), Some(&mut bytes))
    }
    .ok()
    .ok()?;
    let length = units.iter().position(|&unit| unit == 0)?;
    Some(HSTRING::from_wide(&units[..length]))
}

/// Writes the entry, or moves it here from a copy of the add-in in another folder.
pub(crate) fn add() -> Result<()> {
    let class = format!("{{{CLASS:?}}}");
    let library = format!("{}\\InprocServer32", class_key());
    set(&library, None, &path()?)?;
    set(&library, Some(h!("ThreadingModel")), h!("Apartment"))?;
    set(&class_key(), None, h!("DNA Calc clock"))?;
    set(&format!("{}\\ProgID", class_key()), None, &PROG_ID.into())?;
    set(&program_key(), None, h!("DNA Calc clock"))?;
    // Last, because this is what makes the name known.
    set(&format!("{}\\CLSID", program_key()), None, &class.into())
}

/// Removes the entry, unless a copy in another folder has it.
pub(crate) fn remove() -> Result<()> {
    let library = format!("{}\\InprocServer32", class_key());
    if get(&library).is_some_and(|there| path().is_ok_and(|here| !there.to_string_lossy().eq_ignore_ascii_case(&here.to_string_lossy()))) {
        return Ok(());
    }
    for key in [program_key(), class_key()] {
        // SAFETY: both keys are this add-in's own.
        let done = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(key)) };
        if done != ERROR_FILE_NOT_FOUND {
            done.ok()?;
        }
    }
    Ok(())
}

pub(crate) fn tell(text: &str) {
    // SAFETY: both texts live for the call.
    unsafe { MessageBoxW(None, &HSTRING::from(text), h!("DNA Calc clock"), MB_OK | MB_ICONWARNING) };
}
