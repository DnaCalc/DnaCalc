//! The output that this program was started with. An add-in may take the standard handles of the whole process: Jinx points
//! both at its log file, and what the `dnacalc` command answered then stood in that file.
use std::io::{self, Write};

#[cfg(windows)]
mod handles {
    use std::fs::File;
    use std::io::{self, IsTerminal, Write};
    use std::os::windows::io::{AsHandle, AsRawHandle};
    use std::sync::OnceLock;
    use windows_sys::Win32::System::Console::{GetStdHandle, SetStdHandle};

    pub static OUT: OnceLock<Option<Kept>> = OnceLock::new();
    pub static ERR: OnceLock<Option<Kept>> = OnceLock::new();

    /// A copy of a standard handle: closing the first one, as a C runtime does when it gets another, leaves it open.
    pub struct Kept {
        file: File,
        screen: bool,
        which: u32,
    }
    impl Kept {
        pub fn new(stream: &(impl AsHandle + IsTerminal), which: u32) -> Option<Self> {
            let file = File::from(stream.as_handle().try_clone_to_owned().ok()?);
            Some(Self { file, screen: stream.is_terminal(), which })
        }
        pub fn write(&self, bytes: &[u8], through: &mut dyn Write) -> io::Result<()> {
            if !self.screen {
                return (&self.file).write_all(bytes);
            }
            // Only the standard stream writes every character to a console, so it gets its handle back for a moment.
            // SAFETY: both are handles of this process.
            unsafe {
                let taken = GetStdHandle(self.which);
                SetStdHandle(self.which, self.file.as_raw_handle());
                let wrote = through.write_all(bytes).and_then(|()| through.flush());
                SetStdHandle(self.which, taken);
                wrote
            }
        }
    }
}

/// Keep the standard output and error that the program has now. Call it before the first add-in loads.
pub fn keep_output() {
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Console::{STD_ERROR_HANDLE, STD_OUTPUT_HANDLE};
        handles::OUT.get_or_init(|| handles::Kept::new(&io::stdout(), STD_OUTPUT_HANDLE));
        handles::ERR.get_or_init(|| handles::Kept::new(&io::stderr(), STD_ERROR_HANDLE));
    }
}

/// Writes to the output that [`keep_output`] kept, else to the standard one.
pub struct OwnOutput {
    error: bool,
}
/// The program's own standard output.
pub fn own_stdout() -> OwnOutput {
    OwnOutput { error: false }
}
/// The program's own standard error.
pub fn own_stderr() -> OwnOutput {
    OwnOutput { error: true }
}
/// One line of `eprintln` or `println`.
#[doc(hidden)]
pub fn say(error: bool, line: std::fmt::Arguments<'_>) {
    // One write, so that a line stays whole. A program without an output says nothing.
    let _ = OwnOutput { error }.write_all(format!("{line}\n").as_bytes());
}
impl Write for OwnOutput {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let mut through: Box<dyn Write> = if self.error { Box::new(io::stderr()) } else { Box::new(io::stdout()) };
        #[cfg(windows)]
        if let Some(kept) = if self.error { handles::ERR.get() } else { handles::OUT.get() } {
            // Started without one, as from the Start menu: what is there now is an add-in's.
            return kept.as_ref().map_or(Ok(()), |kept| kept.write(bytes, &mut through)).map(|()| bytes.len());
        }
        through.write_all(bytes).map(|()| bytes.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        if self.error { io::stderr().flush() } else { io::stdout().flush() }
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::handles::Kept;
    use std::os::windows::io::IntoRawHandle;
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Console::{GetStdHandle, STD_ERROR_HANDLE, SetStdHandle};

    /// Native-only: Jinx, an add-in for Java, points the standard handles of the whole process at its log.
    #[test]
    fn output_stays_with_the_program_when_an_addin_takes_the_standard_handles() {
        let folder = std::env::temp_dir().join(format!("dnacalc-own-output-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let file = |name: &str| std::fs::File::create(folder.join(name)).unwrap().into_raw_handle();
        let (ours, log) = (file("ours.txt"), file("log.txt"));
        // SAFETY: the handles are this test's; the first standard error is put back before they close.
        let kept = unsafe {
            let before = GetStdHandle(STD_ERROR_HANDLE);
            SetStdHandle(STD_ERROR_HANDLE, ours);
            let kept = Kept::new(&std::io::stderr(), STD_ERROR_HANDLE).unwrap();
            SetStdHandle(STD_ERROR_HANDLE, log);
            CloseHandle(ours);
            kept.write("caf\u{e9} 42".as_bytes(), &mut std::io::stderr()).unwrap();
            SetStdHandle(STD_ERROR_HANDLE, before);
            CloseHandle(log);
            kept
        };
        drop(kept);
        assert_eq!(std::fs::read_to_string(folder.join("ours.txt")).unwrap(), "caf\u{e9} 42");
        assert_eq!(std::fs::read_to_string(folder.join("log.txt")).unwrap(), "");
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
