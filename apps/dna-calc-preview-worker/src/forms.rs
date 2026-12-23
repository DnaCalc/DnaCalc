//! The UserForms of the worker's workbooks, which run on CalcForms and which the page draws. The
//! worker gets no message while a macro runs, so a modal form parks its macro between two inputs.
use calc_host_vba::calcforms::{self, PageLetters};
use calc_host_vba::userforms::{PageForms, PageLink, PagePresenter, set_form_presenter};
use std::{cell::RefCell, collections::VecDeque, rc::Rc, sync::Arc};

/// The page's letter widths, among its messages about forms.
const LETTERS_MARK: &str = "letters\t";

pub(crate) struct WorkerLink {
    post: Box<dyn Fn(String)>,
    inputs: RefCell<VecDeque<String>>,
}

impl WorkerLink {
    /// Show the forms of this thread's workbooks in the page that `post` sends to.
    pub(crate) fn start(post: impl Fn(String) + 'static) -> Rc<Self> {
        let link = Rc::new(Self { post: Box::new(post), inputs: RefCell::default() });
        let forms = PageForms::new();
        forms.set_link(link.clone());
        set_form_presenter(Some(Rc::new(PagePresenter(forms))));
        calcforms::use_for_all_projects();
        calcforms::set_text_shaper(Some(Arc::new(PageLetters)));
        link
    }

    /// Take a message of the page. Whether it is input to a form.
    pub(crate) fn take(&self, message: String) -> Result<bool, String> {
        if let Some(widths) = message.strip_prefix(LETTERS_MARK) {
            return PageLetters::tell(widths).map(|()| false);
        }
        self.inputs.borrow_mut().push_back(message);
        Ok(true)
    }
}

impl PageLink for WorkerLink {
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
