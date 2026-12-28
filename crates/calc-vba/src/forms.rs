//! The windows in which an application shows UserForms. The forms themselves run on CalcForms
//! ([`crate::calcforms`]).

use std::{cell::RefCell, rc::Rc};

mod page;

pub use page::{PageForms, PageLink, PagePresenter};

/// A UserForm the application is being asked to present.
pub struct FormWindow {
    /// The form's caption at Show.
    pub caption: String,
    /// Whether Show waits until the window closes.
    pub modal: bool,
    /// Explicit Left, Top, Width and Height in points, when set by VBA. Left and Top are absent
    /// when `start_up_position` centres the window.
    pub geometry: [Option<f32>; 4],
    /// The form's StartUpPosition: 1 centred on the application's window, 2 on the whole screen;
    /// 0 (Manual) and 3 (Windows Default) at Left and Top, which are 0 when never set.
    pub start_up_position: i16,
}

/// One visible form window supplied by the application. The form draws itself in it: see [`FormView::post`].
pub trait FormView {
    /// Whether the person can still see the form.
    fn visible(&self) -> bool;
    /// Close the form after VBA hides it or drops its instance.
    fn close(&self);
    /// The window's Left and Top in points, when the carrier knows them.
    fn corner(&self) -> Option<[f32; 2]> {
        None
    }
    /// Change the window's title after VBA changes Caption.
    fn set_caption(&self, caption: &str) -> Result<(), String>;
    /// Show the form's new drawing (JSON: `width` and `height` in points, the drawing's `steps` as
    /// calc-form-drawing writes them, and the `pictures` the window has not had).
    fn post(&self, _state: &str) -> Result<(), String> {
        Ok(())
    }
    /// Say what is on the form (JSON, one entry for each visible control), for screen readers.
    fn describe(&self, _controls: &str) -> Result<(), String> {
        Ok(())
    }
    /// Put text that the person copied in the form on the clipboard.
    fn copy(&self, _text: &str) -> Result<(), String> {
        Ok(())
    }
    /// Show this mouse pointer over the form, by the numbers of `fmMousePointer`; 0 is the arrow. A pointer that is a
    /// picture comes as a CSS cursor.
    fn show_pointer(&self, _pointer: i32, _picture: Option<String>) -> Result<(), String> {
        Ok(())
    }
    /// The press that the person holds down repeats, as on a scroll bar's arrow: send a mouse turn
    /// `repeat` for it, the first after five times `delay` milliseconds and the next ones after `delay`.
    fn repeat(&self, _delay: i32) -> Result<(), String> {
        Ok(())
    }
    /// A RefEdit got or lost the focus, or has another text (JSON as [`crate::calcforms`] writes it, or `null` when none
    /// has it): the window lets the person point at cells and sends the turns `pick` and `fold`.
    fn picks(&self, _told: &serde_json::Value) -> Result<(), String> {
        Ok(())
    }
    /// Wait for the person's next input on the form, as [`crate::calcforms::FormInput::turn`] writes
    /// it; `None` when the window closed.
    fn next_input(&self) -> Result<Option<String>, String> {
        Err("the form's window has no input to wait for".into())
    }
    /// Whether [`FormView::next_input`] can hold this thread until the person acts. Where it
    /// cannot, as in a browser's worker, the macro pauses until its host has input for the form.
    fn holds_thread(&self) -> bool {
        true
    }
    /// Whether [`FormView::next_input`] can hold this thread where the macro cannot pause.
    fn can_hold_thread(&self) -> bool {
        self.holds_thread()
    }
    /// The next input already waiting, without blocking (a modeless form).
    fn try_input(&self) -> Result<Option<String>, String> {
        Ok(None)
    }
}

/// The application carrier for a VBA UserForm on the current thread.
pub trait FormPresenter {
    /// Open the window and return a handle to its lifetime.
    fn present(&self, form: &FormWindow) -> Result<Rc<dyn FormView>, String>;
}

thread_local! {
    static PRESENTER: RefCell<Option<Rc<dyn FormPresenter>>> = const { RefCell::new(None) };
}

/// Set the application carrier on its workbook thread.
pub fn set_form_presenter(presenter: Option<Rc<dyn FormPresenter>>) {
    PRESENTER.with(|current| *current.borrow_mut() = presenter);
}

pub(crate) fn presenter() -> Option<Rc<dyn FormPresenter>> {
    PRESENTER.with(|presenter| presenter.borrow().clone())
}
