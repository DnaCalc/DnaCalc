//! How the windows that add-in code makes are scaled.
//!
//! Excel runs add-in code with the thread system aware and mixed hosting on. A program of ours can be per monitor aware,
//! and Windows refuses to put a window of one awareness into a window of the other where neither allows it (dc-ielb8:
//! a web page's window in a task pane). So the thread changes at the boundary: [`AddinScreen::addin`] around every call
//! into add-in code, and [`AddinScreen::program`] around what the program does when that code calls back.
//! Off Windows neither does anything.

/// Until it drops, the thread has the scaling of the one whose code runs.
#[must_use]
pub struct AddinScreen {
    #[cfg(windows)]
    undo: Option<windows::Undo>,
    /// It belongs to its thread.
    _thread: std::marker::PhantomData<*const ()>,
}

impl AddinScreen {
    /// Add-in code runs. Within a call that is already in add-in code this changes nothing.
    pub fn addin() -> Self {
        Self {
            #[cfg(windows)]
            undo: windows::addin(),
            _thread: std::marker::PhantomData,
        }
    }

    /// The program answers add-in code, with its own scaling. Outside add-in code this changes nothing.
    pub fn program() -> Self {
        Self {
            #[cfg(windows)]
            undo: windows::program(),
            _thread: std::marker::PhantomData,
        }
    }
}

#[cfg(windows)]
impl Drop for AddinScreen {
    fn drop(&mut self) {
        if let Some(undo) = self.undo.take() {
            undo.run();
        }
    }
}

#[cfg(windows)]
mod windows {
    use std::cell::Cell;

    // Without the name type, a 32-bit build asks for `SetThreadDpiAwarenessContext@4`, which no Windows has, and doesn't load.
    #[cfg_attr(target_arch = "x86", link(name = "user32", kind = "raw-dylib", import_name_type = "undecorated"))]
    #[cfg_attr(not(target_arch = "x86"), link(name = "user32", kind = "raw-dylib"))]
    unsafe extern "system" {
        fn SetThreadDpiAwarenessContext(context: isize) -> isize;
        fn SetThreadDpiHostingBehavior(value: i32) -> i32;
    }

    /// DPI_AWARENESS_CONTEXT_SYSTEM_AWARE with DPI_HOSTING_BEHAVIOR_MIXED, as Excel 16.0.20729 has them (dc-ielb8).
    const OFFICE: Scale = Scale { awareness: -2, hosting: 1 };

    #[derive(Clone, Copy)]
    struct Scale {
        awareness: isize,
        hosting: i32,
    }

    impl Scale {
        /// Gives the thread this one. Returns the one it had.
        fn set(self) -> Self {
            // SAFETY: both take plain numbers and change this thread alone. A refused value (0, -1) changes nothing.
            unsafe {
                Self {
                    awareness: SetThreadDpiAwarenessContext(self.awareness),
                    hosting: SetThreadDpiHostingBehavior(self.hosting),
                }
            }
        }
    }

    thread_local! {
        /// The program's own, while add-in code runs on this thread.
        static OWN: Cell<Option<Scale>> = const { Cell::new(None) };
    }

    pub(super) struct Undo {
        scale: Scale,
        own: Option<Scale>,
    }

    impl Undo {
        pub(super) fn run(self) {
            self.scale.set();
            OWN.set(self.own);
        }
    }

    pub(super) fn addin() -> Option<Undo> {
        if OWN.get().is_some() {
            return None;
        }
        let scale = OFFICE.set();
        OWN.set(Some(scale));
        Some(Undo { scale, own: None })
    }

    pub(super) fn program() -> Option<Undo> {
        let own = OWN.take()?;
        let scale = own.set();
        Some(Undo { scale, own: Some(own) })
    }

    #[cfg(test)]
    mod tests {
        use crate::AddinScreen;

        #[cfg_attr(target_arch = "x86", link(name = "user32", kind = "raw-dylib", import_name_type = "undecorated"))]
        #[cfg_attr(not(target_arch = "x86"), link(name = "user32", kind = "raw-dylib"))]
        unsafe extern "system" {
            fn GetThreadDpiAwarenessContext() -> isize;
            fn GetAwarenessFromDpiAwarenessContext(context: isize) -> i32;
            fn SetThreadDpiAwarenessContext(context: isize) -> isize;
        }

        #[test]
        fn dc_ielb8_the_thread_is_system_aware_only_while_addin_code_runs() {
            const SYSTEM: i32 = 1;
            const PER_MONITOR: i32 = 2;
            let now = || unsafe { GetAwarenessFromDpiAwarenessContext(GetThreadDpiAwarenessContext()) };
            // Per monitor, as the desktop program is.
            unsafe { SetThreadDpiAwarenessContext(-4) };
            assert_eq!(now(), PER_MONITOR);
            {
                let _addin = AddinScreen::addin();
                assert_eq!(now(), SYSTEM);
                {
                    let _callback = AddinScreen::program();
                    assert_eq!(now(), PER_MONITOR);
                    let _again = AddinScreen::program();
                    assert_eq!(now(), PER_MONITOR);
                    {
                        let _event = AddinScreen::addin();
                        assert_eq!(now(), SYSTEM);
                    }
                    assert_eq!(now(), PER_MONITOR);
                }
                let _nested = AddinScreen::addin();
                assert_eq!(now(), SYSTEM);
            }
            assert_eq!(now(), PER_MONITOR);
        }
    }
}
