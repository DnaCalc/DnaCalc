//! Forms in a page that exchanges messages with the thread of its workbooks: a browser's worker, or the
//! WebView of the Windows app. The thread gets no message while a macro runs, so a modal form parks its
//! macro between two inputs of the person.
use super::PageLetters;
use crate::forms::{FormPresenter, FormView, FormWindow, PageForms, PageLink, PagePresenter, presenter, set_form_presenter};
use std::{cell::RefCell, collections::VecDeque, rc::Rc, sync::Arc};

/// The page's letter widths, among its messages about forms.
pub const LETTERS_MARK: &str = "letters\t";

/// The messages between this thread and the page about forms.
pub struct MessageLink {
    post: Box<dyn Fn(String)>,
    inputs: RefCell<VecDeque<String>>,
}

/// The page shows the forms of CalcForms. A form that cannot run there (its workbook has controls on
/// a sheet, or its design has unknown ones) opens in the application's own window, if it has one.
struct Windows {
    page: PagePresenter,
    own: Option<Rc<dyn FormPresenter>>,
}

impl FormPresenter for Windows {
    fn present(&self, form: &FormWindow) -> Result<Rc<dyn FormView>, String> {
        match &self.own {
            Some(own) if !form.drawn => own.present(form),
            _ => self.page.present(form),
        }
    }
}

impl MessageLink {
    /// Run this thread's forms on CalcForms and show them in the page that `post` sends to.
    pub fn start(post: impl Fn(String) + 'static) -> Rc<Self> {
        let link = Rc::new(Self { post: Box::new(post), inputs: RefCell::default() });
        let forms = PageForms::new();
        forms.set_link(link.clone());
        set_form_presenter(Some(Rc::new(Windows { page: PagePresenter(forms), own: presenter() })));
        super::use_for_all_projects();
        super::set_text_shaper(Some(Arc::new(PageLetters)));
        link
    }

    /// Take a message of the page. Whether it is input to a form, which the host then brings to it.
    pub fn take(&self, message: String) -> Result<bool, String> {
        if let Some(widths) = message.strip_prefix(LETTERS_MARK) {
            return PageLetters::tell(widths).map(|()| false);
        }
        self.inputs.borrow_mut().push_back(message);
        Ok(true)
    }
}

impl PageLink for MessageLink {
    fn send(&self, message: String) -> Result<(), String> {
        (self.post)(message);
        Ok(())
    }

    fn receive(&self) -> Option<String> {
        self.inputs.borrow_mut().pop_front()
    }

    fn wait(&self) -> Option<String> {
        None
    }

    fn can_wait(&self) -> bool {
        false
    }
}
