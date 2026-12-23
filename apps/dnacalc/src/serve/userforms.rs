//! The page as the window of a macro's UserForm (dc-3ir9d). The runtime thread presents the form
//! (calc_vba::forms) to the page the person last acted in; `userform.js` draws it from the JSON
//! model and returns the person's input on the socket's `@form` mark. That input reaches this
//! thread on its own channel, so a modal `Show` can wait for it while its macro holds the owner.

use super::Out;
use calc_host_vba::userforms::{FormPresenter, FormView, FormWindow};
use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    rc::Rc,
    sync::mpsc,
    time::Duration,
};

pub(super) struct BrowserForms {
    outlet: RefCell<Option<mpsc::Sender<Out>>>,
    inputs: mpsc::Receiver<String>,
    /// Input for a form other than the one being waited on (a modeless form under a modal one).
    stash: RefCell<VecDeque<(u64, String)>>,
    next_drawn: Cell<u64>,
}

/// Forms on CalcForms count from here, and DNA Calc's own forms from 1.
const FIRST_DRAWN: u64 = 1 << 40;

impl BrowserForms {
    pub(super) fn new(inputs: mpsc::Receiver<String>) -> Rc<Self> {
        Rc::new(Self {
            outlet: RefCell::new(None),
            inputs,
            stash: RefCell::new(VecDeque::new()),
            next_drawn: Cell::new(FIRST_DRAWN),
        })
    }

    /// The page the person last acted in shows the next form.
    pub(super) fn set_outlet(&self, outlet: mpsc::Sender<Out>) {
        *self.outlet.borrow_mut() = Some(outlet);
    }

    /// The next input for `form`: waiting for it when `wait`.
    fn input(&self, form: u64, outlet: &mpsc::Sender<Out>, wait: bool) -> Result<Option<String>, String> {
        let stashed = {
            let mut stash = self.stash.borrow_mut();
            let at = stash.iter().position(|(id, _)| *id == form);
            at.and_then(|at| stash.remove(at))
        };
        if let Some((_, input)) = stashed {
            return Ok(Some(input));
        }
        loop {
            let text = if wait {
                match self.inputs.recv_timeout(Duration::from_millis(250)) {
                    Ok(text) => text,
                    Err(mpsc::RecvTimeoutError::Timeout) => {
                        // The page went away: the form closes with it.
                        if outlet.send(Out::Probe).is_err() {
                            return Ok(None);
                        }
                        continue;
                    }
                    Err(mpsc::RecvTimeoutError::Disconnected) => return Ok(None),
                }
            } else {
                match self.inputs.try_recv() {
                    Ok(text) => text,
                    Err(_) => return Ok(None),
                }
            };
            let target = serde_json::from_str::<serde_json::Value>(&text)
                .ok()
                .and_then(|value| value.get("form").and_then(serde_json::Value::as_u64));
            match target {
                Some(id) if id == form => return Ok(Some(text)),
                Some(id) => self.stash.borrow_mut().push_back((id, text)),
                None => {}
            }
        }
    }
}

pub(super) struct Presenter(pub(super) Rc<BrowserForms>);

struct BrowserForm {
    forms: Rc<BrowserForms>,
    id: u64,
    outlet: mpsc::Sender<Out>,
    /// The form runs on CalcForms: the page gets drawings and answers with turns.
    drawn: bool,
    open: Cell<bool>,
}

impl BrowserForm {
    fn send(&self, message: serde_json::Value) -> Result<(), String> {
        self.outlet.send(Out::Form(message.to_string())).map_err(|_| "the browser page closed".into())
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
            None => calc_host_vba::calcforms::FormInput::Close.turn(),
        })
    }
}

impl FormPresenter for Presenter {
    fn present(&self, form: &FormWindow) -> Result<Rc<dyn FormView>, String> {
        let outlet = self
            .0
            .outlet
            .borrow()
            .clone()
            .ok_or("no browser page is connected to show the form")?;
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
        outlet
            .send(Out::Form(serde_json::json!({ "open": model }).to_string()))
            .map_err(|_| "the browser page closed")?;
        Ok(Rc::new(BrowserForm {
            forms: self.0.clone(),
            id,
            outlet,
            drawn: form.drawn,
            open: Cell::new(true),
        }))
    }
}

impl FormView for BrowserForm {
    fn visible(&self) -> bool {
        self.open.get()
    }

    fn close(&self) {
        if self.open.replace(false) {
            let _ = self
                .outlet
                .send(Out::Form(serde_json::json!({ "close": self.id }).to_string()));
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

    fn next_input(&self) -> Result<Option<String>, String> {
        let input = self.forms.input(self.id, &self.outlet, true)?;
        if input.is_none() {
            self.open.set(false);
        }
        input.map(|input| self.turn(input)).transpose()
    }

    fn try_input(&self) -> Result<Option<String>, String> {
        self.forms.input(self.id, &self.outlet, false)?.map(|input| self.turn(input)).transpose()
    }
}
