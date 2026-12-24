//! Events for add-ins that have the C API and no COM: `xlDnaObject` with `listen` and `event`.
//!
//! `listen` names an event of the target and a command of the add-in. The host runs the command soon after the
//! event has happened, and the command takes what is waiting with `event`, one event a call, until the answer is
//! `n`. So a handler runs after the change and not within it, and an event that asks whether to go on (`Cancel`) is
//! not offered. Without a command, `listen` stops.
//!
//! `event` answers a table: `s` and the target's number as `listen` gave it, then the event's name, then a row with
//! type and value for each argument, as the answer of a member call has them.

use crate::addin_calls::{AddinObjects, letter, object_kind, pair, word};
use crate::events::EventSource;
use crate::{AutoError, AutoValue, Descriptor, ObjectModel, ObjectRef};
use calc_value::{CalcArray, CalcValue};
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::{Rc, Weak};

/// The events that can be listened to, by the interface that an object's events have.
pub const EVENTS: [(&str, &str, &[&str]); 3] = [
    (
        "_Application",
        "AppEvents",
        &["SheetChange", "SheetCalculate", "SheetSelectionChange", "AfterCalculate", "WindowActivate", "WindowDeactivate"],
    ),
    (
        "_Workbook",
        "WorkbookEvents",
        &["SheetChange", "SheetCalculate", "SheetSelectionChange", "WindowActivate", "WindowDeactivate"],
    ),
    ("_Worksheet", "DocEvents", &["Change", "Calculate", "SelectionChange"]),
];

struct Listener {
    addin: String,
    command: String,
    source: ObjectRef,
    /// The number the add-in knows the source by.
    number: f64,
    interface: &'static str,
    event: &'static str,
}

#[derive(Clone)]
enum Argument {
    Value(AutoValue),
    /// Several listeners can take one acquisition; the last to let it go gives it back.
    Object(Rc<ObjectRef>),
}

struct Told {
    addin: String,
    command: String,
    number: f64,
    event: &'static str,
    args: Vec<Argument>,
}

#[derive(Default)]
pub(crate) struct Listeners {
    /// The add-in whose command runs.
    running: RefCell<String>,
    all: RefCell<Vec<Listener>>,
    waiting: RefCell<VecDeque<Told>>,
}

impl AddinObjects {
    /// The calls from now on are those of `addin`.
    pub fn runs(&self, addin: &str) {
        *self.listeners.running.borrow_mut() = addin.to_owned();
    }

    /// Whether an add-in listens to an event.
    pub fn listens(&self) -> bool {
        !self.listeners.all.borrow().is_empty()
    }

    /// The commands to run for the events that wait: each add-in's once, with the add-in's name.
    pub fn commands_due(&self) -> Vec<(String, String)> {
        let mut due = Vec::new();
        for told in self.listeners.waiting.borrow().iter() {
            let one = (told.addin.clone(), told.command.clone());
            if !due.contains(&one) {
                due.push(one);
            }
        }
        due
    }

    /// `addin` is unloaded, or cannot run its command: it hears nothing more.
    pub fn forget(&self, model: &dyn ObjectModel, addin: &str) {
        self.listeners.all.borrow_mut().retain(|one| one.addin != addin);
        self.drop_waiting(model, |told| told.addin == addin);
    }

    /// Before another workbook is served: only what is said of the Application still holds.
    pub(crate) fn forget_workbook(&self, model: &dyn ObjectModel) {
        self.listeners.all.borrow_mut().retain(|one| one.number == 0.);
        self.drop_waiting(model, |_| true);
    }

    fn drop_waiting(&self, model: &dyn ObjectModel, which: impl Fn(&Told) -> bool) {
        let (gone, kept): (VecDeque<_>, _) = self.listeners.waiting.take().into_iter().partition(which);
        *self.listeners.waiting.borrow_mut() = kept;
        for argument in gone.into_iter().flat_map(|told| told.args) {
            if let Argument::Object(object) = argument {
                let_go(model, object);
            }
        }
    }

    pub(crate) fn listen(&self, source: ObjectRef, number: f64, event: &str, command: &str) -> Result<AutoValue, AutoError> {
        let descriptor = Descriptor::get();
        let class = &descriptor.ty(source.interface).name;
        let offered = EVENTS.iter().find(|(owner, ..)| owner == class);
        let found = offered.and_then(|(_, interface, events)| {
            events.iter().find(|name| name.eq_ignore_ascii_case(event)).map(|name| (*interface, *name))
        });
        let Some((interface, event)) = found else {
            let class = class.trim_start_matches('_');
            return Err(AutoError::not_modelled(format!("the event {class}.{event} for an add-in without COM"), "dc-4oxcr.1"));
        };
        let addin = self.listeners.running.borrow().clone();
        let mut all = self.listeners.all.borrow_mut();
        all.retain(|one| !(one.addin == addin && one.number == number && one.event == event));
        if !command.is_empty() {
            all.push(Listener { addin, command: command.to_owned(), source, number, interface, event });
        }
        Ok(AutoValue::Empty)
    }

    /// The next event that waits for the add-in whose command runs.
    pub(crate) fn next_event(&self) -> Result<CalcValue, AutoError> {
        let mut waiting = self.listeners.waiting.borrow_mut();
        let running = self.listeners.running.borrow();
        let Some(told) = waiting.iter().position(|told| told.addin == *running).and_then(|at| waiting.remove(at)) else {
            return Ok(pair("n", CalcValue::empty()));
        };
        let mut rows = vec![vec![word("s"), CalcValue::number(told.number)], vec![word(told.event), CalcValue::empty()]];
        for argument in told.args {
            rows.push(match argument {
                Argument::Value(value) => {
                    let (letter, cell) = letter(value)?;
                    vec![word(&letter.to_string()), cell]
                }
                Argument::Object(object) => {
                    let kind = object_kind(&object);
                    vec![word(&kind), CalcValue::number(self.hold(object) as f64)]
                }
            });
        }
        Ok(CalcValue::array(CalcArray::from_rows(rows).expect("rows of two")))
    }

    fn tell(&self, source: &ObjectRef, interface: &str, event: &str, args: Vec<Argument>) {
        let mut waiting = self.listeners.waiting.borrow_mut();
        for one in self.listeners.all.borrow().iter() {
            if one.interface != interface || one.event != event || one.source != *source {
                continue;
            }
            let args = args.clone();
            // One that is still waiting says all that a second one could: the handler reads the cells as they are then.
            let same = |told: &Told| told.addin == one.addin && told.number == one.number && told.event == event && same(&told.args, &args);
            if event.ends_with("Calculate") && waiting.iter().any(same) {
                continue;
            }
            waiting.push_back(Told { addin: one.addin.clone(), command: one.command.clone(), number: one.number, event: one.event, args });
        }
    }
}

/// Whether both have the same objects, and nothing else.
fn same(one: &[Argument], other: &[Argument]) -> bool {
    one.len() == other.len()
        && one.iter().zip(other).all(|pair| matches!(pair, (Argument::Object(one), Argument::Object(other)) if one == other))
}

/// Give up a share of an object, and with the last one the object.
pub(crate) fn let_go(model: &dyn ObjectModel, object: Rc<ObjectRef>) {
    if let Some(object) = Rc::into_inner(object) {
        model.released(&object);
    }
}

/// The events of one workbook on their way to the add-ins, while the add-ins' commands run on that workbook.
pub struct AddinEvents {
    objects: Rc<AddinObjects>,
    model: Weak<dyn ObjectModel>,
    on: Rc<Cell<bool>>,
}

impl AddinEvents {
    /// `on` ends it: a session's observer cannot be taken off when the session is out of reach.
    pub fn new(objects: Rc<AddinObjects>, model: Weak<dyn ObjectModel>, on: Rc<Cell<bool>>) -> Self {
        Self { objects, model, on }
    }
}

impl EventSource for AddinEvents {
    fn raise(&self, source: &ObjectRef, interface: &str, event: &str, args: &[AutoValue]) -> Result<(), AutoError> {
        let Some(model) = self.model.upgrade() else { return Ok(()) };
        let args: Vec<_> = args
            .iter()
            .map(|value| match value {
                AutoValue::Object(object) => Argument::Object(Rc::new(object.clone())),
                value => Argument::Value(value.clone()),
            })
            .collect();
        if self.on.get() {
            self.objects.tell(source, interface, event, args.clone());
        }
        for argument in args {
            if let Argument::Object(object) = argument {
                let_go(model.as_ref(), object);
            }
        }
        Ok(())
    }
}
