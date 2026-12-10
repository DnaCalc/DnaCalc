//! The native file open and save dialogs.
//!
//! They block the calling thread until the person answers, so an application opens one from a
//! command it handles, never from a pump. A cancelled dialog is `Ok(None)`. Only the filter text,
//! which is plain data, is checked by this package's tests: opening a dialog needs a person.
use std::path::PathBuf;
use windows_sys::Win32::{
    Foundation::HWND,
    UI::Controls::Dialogs::{
        CommDlgExtendedError, GetOpenFileNameW, GetSaveFileNameW, OFN_EXPLORER, OFN_FILEMUSTEXIST,
        OFN_NOCHANGEDIR, OFN_OVERWRITEPROMPT, OFN_PATHMUSTEXIST, OPENFILENAMEW,
    },
};

/// One entry of a dialog's file type list: a name and the patterns it shows (`*.xll;*.xlam`).
#[derive(Clone, Copy, Debug)]
pub struct FileFilter<'a> {
    pub name: &'a str,
    pub patterns: &'a str,
}

/// The double-null-terminated list the dialog reads: `name\0patterns\0` for each filter.
pub fn filter_text(filters: &[FileFilter<'_>]) -> Vec<u16> {
    let mut out = Vec::new();
    for filter in filters {
        out.extend(filter.name.encode_utf16());
        out.push(0);
        out.extend(filter.patterns.encode_utf16());
        out.push(0);
    }
    out.push(0);
    out
}

/// The file the person chooses to open, or `None` when they cancel.
pub fn open_file(
    owner: HWND,
    title: &str,
    filters: &[FileFilter<'_>],
) -> Result<Option<PathBuf>, String> {
    run(owner, title, filters, None, false, "")
}

/// The file the person chooses to save as (asking before it replaces one), or `None` when they
/// cancel. `extension` is added to a name given without one, without its dot.
pub fn save_file(
    owner: HWND,
    title: &str,
    filters: &[FileFilter<'_>],
    extension: &str,
) -> Result<Option<PathBuf>, String> {
    run(owner, title, filters, Some(extension), true, "")
}

/// As [`save_file`], with `name` offered as the file's name; a full path also opens the dialog in
/// its folder.
pub fn save_file_named(
    owner: HWND,
    title: &str,
    filters: &[FileFilter<'_>],
    name: &str,
    extension: &str,
) -> Result<Option<PathBuf>, String> {
    run(owner, title, filters, Some(extension), true, name)
}

fn run(
    owner: HWND,
    title: &str,
    filters: &[FileFilter<'_>],
    extension: Option<&str>,
    save: bool,
    name: &str,
) -> Result<Option<PathBuf>, String> {
    let filter = filter_text(filters);
    let title: Vec<u16> = title.encode_utf16().chain(Some(0)).collect();
    let extension: Option<Vec<u16>> = extension.map(|e| e.encode_utf16().chain(Some(0)).collect());
    let mut buffer = vec![0u16; 32 * 1024];
    for (slot, unit) in buffer[..32 * 1024 - 1].iter_mut().zip(name.encode_utf16()) {
        *slot = unit;
    }
    let mut dialog: OPENFILENAMEW = unsafe { std::mem::zeroed() };
    dialog.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
    dialog.hwndOwner = owner;
    dialog.lpstrFilter = filter.as_ptr();
    dialog.nFilterIndex = 1;
    dialog.lpstrFile = buffer.as_mut_ptr();
    dialog.nMaxFile = buffer.len() as u32;
    dialog.lpstrTitle = title.as_ptr();
    dialog.lpstrDefExt = extension.as_ref().map_or(std::ptr::null(), |e| e.as_ptr());
    dialog.Flags = OFN_EXPLORER | OFN_NOCHANGEDIR | OFN_PATHMUSTEXIST;
    if save {
        dialog.Flags |= OFN_OVERWRITEPROMPT;
    } else {
        dialog.Flags |= OFN_FILEMUSTEXIST;
    }
    // SAFETY: every pointer in `dialog` is to a buffer that outlives the call.
    let chosen = unsafe {
        if save {
            GetSaveFileNameW(&mut dialog)
        } else {
            GetOpenFileNameW(&mut dialog)
        }
    };
    if chosen == 0 {
        return match unsafe { CommDlgExtendedError() } {
            0 => Ok(None),
            code => Err(format!("file dialog failed: {code:#x}")),
        };
    }
    let length = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
    Ok(Some(PathBuf::from(String::from_utf16_lossy(
        &buffer[..length],
    ))))
}

/// What a [`message`] box offers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Buttons {
    Ok,
    YesNo,
    YesNoCancel,
    /// Yes, No and Cancel, labelled Save, Don't Save and Cancel, as Excel asks before closing a
    /// changed workbook. Save answers [`Pressed::Yes`] and Don't Save [`Pressed::No`].
    SaveDontSaveCancel,
}

/// What the person pressed in a [`message`] box.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pressed {
    Ok,
    Yes,
    No,
    Cancel,
}

/// A message box over `owner` (none when null), which blocks until the person answers. Closing the
/// box counts as Cancel (or No when there is no Cancel).
pub fn message(owner: HWND, title: &str, text: &str, buttons: Buttons, warning: bool) -> Pressed {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        IDCANCEL, IDOK, IDYES, MB_ICONERROR, MB_ICONQUESTION, MB_ICONWARNING, MB_OK, MB_YESNO,
        MB_YESNOCANCEL, MessageBoxW,
    };
    let wide = |text: &str| text.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
    let kind = match buttons {
        Buttons::Ok => MB_OK,
        Buttons::YesNo => MB_YESNO,
        Buttons::YesNoCancel | Buttons::SaveDontSaveCancel => MB_YESNOCANCEL,
    } | if warning {
        MB_ICONERROR
    } else if buttons == Buttons::SaveDontSaveCancel {
        MB_ICONWARNING
    } else {
        MB_ICONQUESTION
    };
    let labels = (buttons == Buttons::SaveDontSaveCancel)
        .then(|| SaveLabels::install(owner))
        .flatten();
    let answer = unsafe { MessageBoxW(owner, wide(text).as_ptr(), wide(title).as_ptr(), kind) };
    drop(labels);
    match answer {
        IDOK => Pressed::Ok,
        IDYES => Pressed::Yes,
        IDCANCEL => Pressed::Cancel,
        _ => Pressed::No,
    }
}

/// While it lives, the next message box on the owner's thread has its Yes and No buttons labelled
/// Save and Don't Save. Windows names a message box's buttons itself; a program relabels them as
/// the box is activated (a computer-based-training hook on its own thread).
struct SaveLabels(windows_sys::Win32::UI::WindowsAndMessaging::HHOOK);

impl SaveLabels {
    /// `None` when the owner is none or the hook cannot be set: the box then says Yes and No.
    fn install(owner: HWND) -> Option<Self> {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            GetWindowThreadProcessId, SetWindowsHookExW, WH_CBT,
        };
        if owner.is_null() {
            return None;
        }
        // SAFETY: `owner` is a window handle; the hook watches its thread alone (the caller's, which
        // shows the box) and is removed when `self` drops.
        let hook = unsafe {
            let thread = GetWindowThreadProcessId(owner, std::ptr::null_mut());
            SetWindowsHookExW(WH_CBT, Some(label_save_buttons), std::ptr::null_mut(), thread)
        };
        (!hook.is_null()).then_some(Self(hook))
    }
}

impl Drop for SaveLabels {
    fn drop(&mut self) {
        // SAFETY: the hook was set by `install` and is removed once.
        unsafe { windows_sys::Win32::UI::WindowsAndMessaging::UnhookWindowsHookEx(self.0) };
    }
}

unsafe extern "system" fn label_save_buttons(
    code: i32,
    w: windows_sys::Win32::Foundation::WPARAM,
    l: windows_sys::Win32::Foundation::LPARAM,
) -> windows_sys::Win32::Foundation::LRESULT {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, GetClassNameW, HCBT_ACTIVATE, IDNO, IDYES, SetDlgItemTextW,
    };
    if code == HCBT_ACTIVATE as i32 {
        let window = w as HWND;
        let mut class = [0u16; 16];
        // SAFETY: Windows gives HCBT_ACTIVATE the window being activated; `class` outlives the call.
        let length = unsafe { GetClassNameW(window, class.as_mut_ptr(), class.len() as i32) };
        // A message box is a dialog, of class #32770.
        if String::from_utf16_lossy(&class[..length.max(0) as usize]) == "#32770" {
            for (button, label) in [(IDYES, "&Save"), (IDNO, "Do&n't Save")] {
                let label: Vec<u16> = label.encode_utf16().chain(Some(0)).collect();
                // SAFETY: `label` is null-terminated and outlives the call.
                unsafe { SetDlgItemTextW(window, button, label.as_ptr()) };
            }
        }
    }
    // SAFETY: passes the hook's own arguments on.
    unsafe { CallNextHookEx(std::ptr::null_mut(), code, w, l) }
}

/// Opens `url` in the person's default browser.
pub fn open_url(url: &str) {
    use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
    let wide = |text: &str| text.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
    unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            wide("open").as_ptr(),
            wide(url).as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Native-only: the filter list is name and patterns pairs ending in an empty entry.
    #[test]
    fn filters_become_a_double_null_terminated_list() {
        let text = filter_text(&[
            FileFilter {
                name: "Add-ins",
                patterns: "*.xll;*.xlam",
            },
            FileFilter {
                name: "All",
                patterns: "*.*",
            },
        ]);
        let expected: Vec<u16> = "Add-ins\0*.xll;*.xlam\0All\0*.*\0\0"
            .encode_utf16()
            .collect();
        assert_eq!(text, expected);
        assert_eq!(filter_text(&[]), [0]);
    }
}
