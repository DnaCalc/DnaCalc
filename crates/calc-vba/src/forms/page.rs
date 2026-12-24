//! The windows of UserForms in a page that `userform.js` draws (dc-3ir9d). A form travels to the
//! page as JSON and the person's input comes back the same way. Each application gives the link
//! between its workbook thread and its page.

use super::{FormPresenter, FormView, FormWindow};
use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    rc::Rc,
};

/// What carries messages between the workbook's thread and the page that shows its forms.
pub trait PageLink {
    /// Send the page a message. It fails when the page is gone.
    fn send(&self, message: String) -> Result<(), String>;
    /// The page's next message, if one is here.
    fn receive(&self) -> Option<String>;
    /// Hold this thread until the page sends a message; `None` when the page is gone.
    fn wait(&self) -> Option<String>;
    /// Whether [`PageLink::wait`] can hold this thread. A browser's worker gets no message while it runs.
    fn can_wait(&self) -> bool;
    /// Whether the macro of a modal form on CalcForms should pause between two inputs, so that this
    /// thread serves the page meanwhile, also where [`PageLink::wait`] could hold it.
    fn prefers_pause(&self) -> bool {
        !self.can_wait()
    }
}

/// Forms on CalcForms count from here, and DNA Calc's own forms from 1.
const FIRST_DRAWN: u64 = 1 << 40;

/// The page that shows the forms of this thread's workbooks.
pub struct PageForms {
    link: RefCell<Option<Rc<dyn PageLink>>>,
    /// Input for a form other than the one asked about (a modeless form under a modal one).
    stash: RefCell<VecDeque<(u64, String)>>,
    next_drawn: Cell<u64>,
}

impl PageForms {
    /// Forms without a page yet.
    pub fn new() -> Rc<Self> {
        Rc::new(Self {
            link: RefCell::new(None),
            stash: RefCell::new(VecDeque::new()),
            next_drawn: Cell::new(FIRST_DRAWN),
        })
    }

    /// The page behind `link` shows the next form.
    pub fn set_link(&self, link: Rc<dyn PageLink>) {
        *self.link.borrow_mut() = Some(link);
    }

    fn input(&self, form: u64, link: &dyn PageLink, wait: bool) -> Option<String> {
        let stashed = {
            let mut stash = self.stash.borrow_mut();
            let at = stash.iter().position(|(id, _)| *id == form);
            at.and_then(|at| stash.remove(at))
        };
        if let Some((_, input)) = stashed {
            return Some(input);
        }
        loop {
            let text = if wait { link.wait() } else { link.receive() }?;
            let target = serde_json::from_str::<serde_json::Value>(&text)
                .ok()
                .and_then(|value| value.get("form").and_then(serde_json::Value::as_u64));
            match target {
                Some(id) if id == form => return Some(text),
                Some(id) => self.stash.borrow_mut().push_back((id, text)),
                None => {}
            }
        }
    }
}

/// Presents forms in the page of its [`PageForms`].
pub struct PagePresenter(pub Rc<PageForms>);

struct PageForm {
    forms: Rc<PageForms>,
    id: u64,
    link: Rc<dyn PageLink>,
    /// The form runs on CalcForms: the page gets drawings and answers with turns.
    drawn: bool,
    open: Cell<bool>,
}

impl PageForm {
    fn send(&self, message: serde_json::Value) -> Result<(), String> {
        self.link.send(message.to_string())
    }

    /// The person's input as the form's runtime reads it.
    fn turn(&self, input: String) -> Result<String, String> {
        if !self.drawn {
            return Ok(input);
        }
        let input: serde_json::Value = serde_json::from_str(&input).map_err(|error| error.to_string())?;
        // The window's own close button says so as it does for every form.
        Ok(match input["turn"].as_str() {
            Some(turn) => turn.into(),
            None => crate::calcforms::FormInput::Close.turn(),
        })
    }
}

impl FormPresenter for PagePresenter {
    fn present(&self, form: &FormWindow) -> Result<Rc<dyn FormView>, String> {
        let link = self.0.link.borrow().clone().ok_or("no browser page is connected to show the form")?;
        if form.modal && !form.drawn && !link.can_wait() {
            return Err("this form cannot be shown modally in a browser page yet".into());
        }
        let mut model: serde_json::Value = match &form.model {
            Some(model) => serde_json::from_str(model).map_err(|error| error.to_string())?,
            // A form without saved controls: its caption over an empty client area.
            None => serde_json::json!({
                "form": 0, "caption": form.caption, "width": 304, "height": 160,
                "left": form.geometry[0].map(|left| left * 4.0 / 3.0), "top": form.geometry[1].map(|top| top * 4.0 / 3.0),
                "back": "#f0f0f0", "fore": "#000000", "controls": [], "focus": null,
                "font": {"name": "Tahoma", "size": 10.67, "bold": false, "italic": false, "underline": false, "strike": false},
            }),
        };
        if form.drawn {
            model["form"] = self.0.next_drawn.replace(self.0.next_drawn.get() + 1).into();
            model["drawn"] = true.into();
            for (at, side) in ["width", "height"].into_iter().enumerate() {
                if let Some(size) = form.geometry[at + 2] {
                    model[side] = (size * 4.0 / 3.0).into();
                }
            }
        }
        model["modal"] = serde_json::Value::Bool(form.modal);
        model["startUp"] = form.start_up_position.into();
        let id = model["form"].as_u64().unwrap_or(0);
        link.send(serde_json::json!({ "open": model }).to_string())?;
        Ok(Rc::new(PageForm { forms: self.0.clone(), id, link, drawn: form.drawn, open: Cell::new(true) }))
    }
}

impl FormView for PageForm {
    fn visible(&self) -> bool {
        self.open.get()
    }

    fn close(&self) {
        if self.open.replace(false) {
            // The page may be gone, and its window with it.
            let _ = self.send(serde_json::json!({ "close": self.id }));
            self.forms.stash.borrow_mut().retain(|(id, _)| *id != self.id);
        }
    }

    fn set_caption(&self, caption: &str) -> Result<(), String> {
        if self.drawn {
            return self.send(serde_json::json!({ "state": { "form": self.id, "caption": caption } }));
        }
        // The caption travels with the form's next state.
        Ok(())
    }

    fn wait_until_closed(&self) -> Result<(), String> {
        while self.open.get() {
            match self.next_input()? {
                Some(input) if input.contains("\"close\"") => self.close(),
                Some(_) => {}
                None => self.open.set(false),
            }
        }
        Ok(())
    }

    fn post(&self, state: &str) -> Result<(), String> {
        let mut state: serde_json::Value = serde_json::from_str(state).map_err(|error| error.to_string())?;
        if self.drawn {
            state["form"] = self.id.into();
        }
        self.send(serde_json::json!({ "state": state }))
    }

    fn describe(&self, controls: &str) -> Result<(), String> {
        let controls: serde_json::Value = serde_json::from_str(controls).map_err(|error| error.to_string())?;
        self.send(serde_json::json!({ "state": { "form": self.id, "controls": controls } }))
    }

    fn show_pointer(&self, pointer: i32) -> Result<(), String> {
        self.send(serde_json::json!({ "state": { "form": self.id, "pointer": pointer } }))
    }

    fn repeat(&self, delay: i32) -> Result<(), String> {
        self.send(serde_json::json!({ "state": { "form": self.id, "repeat": delay } }))
    }

    fn copy(&self, text: &str) -> Result<(), String> {
        self.send(serde_json::json!({ "copy": text }))
    }

    fn next_input(&self) -> Result<Option<String>, String> {
        let input = self.forms.input(self.id, &*self.link, true);
        if input.is_none() {
            self.open.set(false);
        }
        input.map(|input| self.turn(input)).transpose()
    }

    fn holds_thread(&self) -> bool {
        if self.drawn { !self.link.prefers_pause() } else { self.link.can_wait() }
    }

    fn can_hold_thread(&self) -> bool {
        self.link.can_wait()
    }

    fn try_input(&self) -> Result<Option<String>, String> {
        self.forms.input(self.id, &*self.link, false).map(|input| self.turn(input)).transpose()
    }
}
