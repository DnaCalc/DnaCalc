//! The page as the window of a macro's UserForm (dc-3ir9d). The runtime thread shows the form in the
//! page the person last acted in. The person's input comes back on the socket's `@form` mark and
//! reaches this thread on its own channel, so a modal `Show` can wait for it while its macro holds
//! the owner.

use super::Out;
use calc_host_vba::userforms::{PageForms, PageLink, PagePresenter};
use std::{cell::RefCell, collections::VecDeque, rc::Rc, sync::mpsc, time::Duration};

pub(super) struct BrowserForms {
    pub(super) shown: Rc<PageForms>,
    inputs: Rc<Inputs>,
    /// Forms run on CalcForms: the macro of a modal one pauses, so that a message box of its code can
    /// come and go while the form is open.
    pub(super) calcforms: bool,
}

/// The person's input to forms, in order: what the owner has seen come, then what is still in the channel.
struct Inputs {
    seen: RefCell<VecDeque<String>>,
    channel: mpsc::Receiver<String>,
}

impl BrowserForms {
    pub(super) fn new(inputs: mpsc::Receiver<String>, calcforms: bool) -> Self {
        let inputs = Inputs { seen: RefCell::default(), channel: inputs };
        Self { shown: PageForms::new(), inputs: Rc::new(inputs), calcforms }
    }

    /// Whether input came since the last call.
    pub(super) fn came(&self) -> bool {
        let mut seen = self.inputs.seen.borrow_mut();
        let before = seen.len();
        seen.extend(self.inputs.channel.try_iter());
        seen.len() > before
    }

    pub(super) fn presenter(&self) -> PagePresenter {
        PagePresenter(self.shown.clone())
    }

    /// The page the person last acted in shows the next form.
    pub(super) fn set_outlet(&self, outlet: mpsc::Sender<Out>) {
        self.shown.set_link(Rc::new(SocketLink { outlet, inputs: self.inputs.clone(), pauses: self.calcforms }));
    }
}

struct SocketLink {
    outlet: mpsc::Sender<Out>,
    inputs: Rc<Inputs>,
    pauses: bool,
}

impl PageLink for SocketLink {
    fn send(&self, message: String) -> Result<(), String> {
        self.outlet.send(Out::Form(message)).map_err(|_| "the browser page closed".into())
    }

    fn receive(&self) -> Option<String> {
        let seen = self.inputs.seen.borrow_mut().pop_front();
        seen.or_else(|| self.inputs.channel.try_recv().ok())
    }

    fn wait(&self) -> Option<String> {
        let seen = self.inputs.seen.borrow_mut().pop_front();
        if seen.is_some() {
            return seen;
        }
        loop {
            match self.inputs.channel.recv_timeout(Duration::from_millis(250)) {
                Ok(text) => return Some(text),
                // The page went away: the form closes with it.
                Err(mpsc::RecvTimeoutError::Timeout) => self.outlet.send(Out::Probe).ok()?,
                Err(mpsc::RecvTimeoutError::Disconnected) => return None,
            }
        }
    }

    fn can_wait(&self) -> bool {
        true
    }

    fn prefers_pause(&self) -> bool {
        self.pauses
    }
}
