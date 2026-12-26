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
}

/// What a page says to its forms, with the number of its connection.
pub(super) type Input = (u64, String);

/// The input that may wait for its form. Far more than a person gives: beyond it the oldest goes.
const MOST_WAITING: usize = 4096;

/// The person's input to forms, in order: what the owner has seen come, then what is still in the channel.
struct Inputs {
    seen: RefCell<VecDeque<Input>>,
    channel: mpsc::Receiver<Input>,
}

impl Inputs {
    /// Take in what is in the channel. Whether that was anything.
    fn take_in(&self) -> bool {
        let mut came = false;
        for input in self.channel.try_iter() {
            self.keep(input);
            came = true;
        }
        came
    }

    fn keep(&self, input: Input) {
        let mut seen = self.seen.borrow_mut();
        if seen.len() == MOST_WAITING {
            seen.pop_front();
        }
        seen.push_back(input);
    }

    /// The oldest input of this page. A form hears only the page that shows it.
    fn of(&self, page: u64) -> Option<String> {
        let mut seen = self.seen.borrow_mut();
        let at = seen.iter().position(|(from, _)| *from == page)?;
        seen.remove(at).map(|(_, text)| text)
    }
}

impl BrowserForms {
    pub(super) fn new(inputs: mpsc::Receiver<Input>) -> Self {
        let inputs = Inputs { seen: RefCell::default(), channel: inputs };
        Self { shown: PageForms::new(), inputs: Rc::new(inputs) }
    }

    /// Whether input came since the last call.
    pub(super) fn came(&self) -> bool {
        self.inputs.take_in()
    }

    /// The page went away, and what it said with it.
    pub(super) fn left(&self, page: u64) {
        self.inputs.take_in();
        self.inputs.seen.borrow_mut().retain(|(from, _)| *from != page);
    }

    pub(super) fn presenter(&self) -> PagePresenter {
        PagePresenter(self.shown.clone())
    }

    /// The page the person last acted in shows the next form.
    pub(super) fn set_outlet(&self, page: u64, outlet: mpsc::Sender<Out>) {
        self.shown.set_link(Rc::new(SocketLink { page, outlet, inputs: self.inputs.clone() }));
    }
}

struct SocketLink {
    page: u64,
    outlet: mpsc::Sender<Out>,
    inputs: Rc<Inputs>,
}

impl PageLink for SocketLink {
    fn send(&self, message: String) -> Result<(), String> {
        self.outlet.send(Out::Form(message)).map_err(|_| "the browser page closed".into())
    }

    fn receive(&self) -> Option<String> {
        self.inputs.take_in();
        self.inputs.of(self.page)
    }

    fn wait(&self) -> Option<String> {
        loop {
            if let Some(text) = self.receive() {
                return Some(text);
            }
            match self.inputs.channel.recv_timeout(Duration::from_millis(250)) {
                Ok(input) => self.inputs.keep(input),
                // The page went away: the form closes with it.
                Err(mpsc::RecvTimeoutError::Timeout) => self.outlet.send(Out::Probe).ok()?,
                Err(mpsc::RecvTimeoutError::Disconnected) => return None,
            }
        }
    }

    fn can_wait(&self) -> bool {
        true
    }

    /// A message box of the form's code can come and go while the form is open.
    fn prefers_pause(&self) -> bool {
        true
    }
}
