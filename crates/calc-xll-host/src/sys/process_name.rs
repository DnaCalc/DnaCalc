//! What a published Excel-DNA loader hears when it asks for the name of this program (dc-2ds8u).
//!
//! The loader in an Excel-DNA .xll takes every program that is not called EXCEL.EXE for a worker of a cluster. It then puts
//! a .NET Framework add-in into the program's own application domain, where the libraries and the .config beside it are not
//! found, and it shows no message when it fails. The switch EXCELDNA_ASSUME_EXCEL_PROCESS ([`crate`]'s callers set it) is
//! only in versions after 1.9.0. For the others, this module changes the entry for GetModuleFileNameW in the import table
//! of that one .xll: the question for the program's own file is answered with EXCEL.EXE in our folder. Every other question,
//! and every other module, gets Windows' own answer.
use std::ffi::{CStr, c_void};
use std::path::PathBuf;

type FileName = unsafe extern "system" fn(*mut c_void, *mut u16, u32) -> u32;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleFileNameW(module: *mut c_void, path: *mut u16, length: u32) -> u32;
    fn VirtualProtect(address: *mut c_void, size: usize, protection: u32, before: *mut u32) -> i32;
    fn SetLastError(code: u32);
}

#[link(name = "dbghelp")]
unsafe extern "system" {
    fn ImageDirectoryEntryToData(base: *mut c_void, mapped_as_image: u8, directory: u16, size: *mut u32) -> *mut c_void;
}

/// A library that a module imports from (IMAGE_IMPORT_DESCRIPTOR).
#[repr(C)]
struct Import {
    names: u32,
    time: u32,
    forwarder: u32,
    library: u32,
    addresses: u32,
}

/// `loader`, the bytes of an .xll with Excel-DNA's loader in it: whether it asks for the switch by itself.
pub(super) fn knows_the_switch(loader: &[u8]) -> bool {
    let switch: Vec<u8> = "EXCELDNA_ASSUME_EXCEL_PROCESS".encode_utf16().flat_map(u16::to_le_bytes).collect();
    loader.windows(switch.len()).any(|at| at == switch)
}

/// Answer EXCEL.EXE to `module` from now on. False when it does not import the question.
///
/// # Safety
/// `module` is a loaded module, and no other thread runs code of it yet.
pub(super) unsafe fn answer_excel(module: *mut c_void) -> bool {
    unsafe { replace_import(module, c"KERNEL32.dll", c"GetModuleFileNameW", as_excel as FileName as usize) }.is_some()
}

unsafe extern "system" fn as_excel(module: *mut c_void, path: *mut u16, length: u32) -> u32 {
    const INSUFFICIENT_BUFFER: u32 = 122;
    if !module.is_null() || path.is_null() || length == 0 {
        // SAFETY: the caller's own arguments.
        return unsafe { GetModuleFileNameW(module, path, length) };
    }
    let own = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("EXCEL.EXE")).with_file_name("EXCEL.EXE");
    let name = super::wide(own.as_os_str());
    let size = length as usize;
    // SAFETY: the caller gives `length` characters. As Windows does, a name that is too long is cut and still ends in 0.
    unsafe {
        if name.len() <= size {
            std::ptr::copy_nonoverlapping(name.as_ptr(), path, name.len());
            SetLastError(0);
            return name.len() as u32 - 1;
        }
        std::ptr::copy_nonoverlapping(name.as_ptr(), path, size - 1);
        *path.add(size - 1) = 0;
        SetLastError(INSUFFICIENT_BUFFER);
    }
    length
}

/// Put `address` where `module` keeps the address of `function` of `library`. Returns what stood there.
///
/// # Safety
/// As [`answer_excel`]; `address` is a function with the same signature.
unsafe fn replace_import(module: *mut c_void, library: &CStr, function: &CStr, address: usize) -> Option<usize> {
    const IMPORTS: u16 = 1;
    const READ_WRITE: u32 = 4;
    const BY_NUMBER: usize = 1 << (usize::BITS - 1);
    let base = module.cast::<u8>();
    let mut size = 0;
    // SAFETY: Windows has mapped the module and read these same tables of it.
    unsafe {
        let mut import = ImageDirectoryEntryToData(module, 1, IMPORTS, &mut size).cast::<Import>();
        if import.is_null() {
            return None;
        }
        while (*import).library != 0 {
            let of = CStr::from_ptr(base.add((*import).library as usize).cast());
            if of.to_bytes().eq_ignore_ascii_case(library.to_bytes()) && (*import).names != 0 {
                let mut name = base.add((*import).names as usize).cast::<usize>();
                let mut place = base.add((*import).addresses as usize).cast::<usize>();
                while *name != 0 {
                    // Two bytes with a hint come before the name.
                    if *name & BY_NUMBER == 0 && CStr::from_ptr(base.add(*name + 2).cast()) == function {
                        let mut before = 0;
                        if VirtualProtect(place.cast(), size_of::<usize>(), READ_WRITE, &mut before) == 0 {
                            return None;
                        }
                        let old = place.replace(address);
                        VirtualProtect(place.cast(), size_of::<usize>(), before, &mut before);
                        return Some(old);
                    }
                    name = name.add(1);
                    place = place.add(1);
                }
            }
            import = import.add(1);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(question: FileName, module: *mut c_void, room: usize) -> (u32, String) {
        let mut path = vec![0xffff_u16; room];
        let length = unsafe { question(module, path.as_mut_ptr(), room as u32) };
        let end = path.iter().position(|unit| *unit == 0).expect("it ends");
        (length, String::from_utf16_lossy(&path[..end]))
    }

    #[test]
    fn dc_2ds8u_only_the_programs_own_name_is_answered_with_excel() {
        let (length, name) = ask(as_excel, std::ptr::null_mut(), 1024);
        assert!(name.ends_with("\\EXCEL.EXE"), "{name}");
        assert_eq!(length as usize, name.encode_utf16().count());
        // Too little room: cut, as Windows does it.
        let (short, cut) = ask(as_excel, std::ptr::null_mut(), 5);
        assert_eq!((short, cut.as_str()), (5, &name[..4]));
        let kernel = super::super::module_handle_by_path(std::path::Path::new("kernel32.dll"));
        assert_eq!(ask(as_excel, kernel, 1024), ask(GetModuleFileNameW, kernel, 1024));
    }

    /// `DNA_CALC_EXCELDNA_XLL`: a published .xll.
    #[test]
    #[ignore = "needs a published Excel-DNA .xll"]
    fn dc_2ds8u_a_published_loader_has_the_question() {
        let file = PathBuf::from(std::env::var_os("DNA_CALC_EXCELDNA_XLL").expect("a file"));
        let module = super::super::Module::load(&file).unwrap();
        assert!(module.is_excel_dna());
        assert!(!knows_the_switch(&std::fs::read(&file).unwrap()));
        let ours = as_excel as FileName as usize;
        // The load has put ours there.
        let there = unsafe { replace_import(module.handle, c"kernel32.dll", c"GetModuleFileNameW", ours) };
        assert_eq!(there, Some(ours));
    }
}
