//! Events for add-ins that have the C API and no COM: `xlDnaObject` with `listen` and `event`.
//!
//! `listen` names an event of the target and a command of the add-in. The host runs the command soon after the
//! event has happened, and the command takes what is waiting with `event`, one event a call, until the answer is
//! `n`. So a handler runs after the change and not within it. Without a command, `listen` stops.
//!
//! An event that asks whether to go on, such as `WorkbookBeforeSave`, has `Cancel` as its last argument. Its command
//! runs before the host goes on, and `cancel` with a logical answers. Such an event can be listened to where the program
//! can run a command at once ([`AddinEvents::new`]).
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
pub const EVENTS: [(&str, &str, &[&str]); 5] = [
    (
        "_Application",
        "AppEvents",
        &[
            "SheetChange", "SheetCalculate", "SheetSelectionChange", "AfterCalculate", "WindowActivate", "WindowDeactivate",
            "NewWorkbook", "WorkbookOpen", "WorkbookBeforeSave", "WorkbookAfterSave", "WorkbookBeforeClose", "WorkbookBeforePrint",
            "WorkbookNewSheet", "SheetActivate", "SheetDeactivate", "SheetBeforeDoubleClick", "SheetBeforeRightClick",
            "WorkbookActivate", "WorkbookDeactivate", "SheetFollowHyperlink",
        ],
    ),
    (
        "_Workbook",
        "WorkbookEvents",
        &[
            "SheetChange", "SheetCalculate", "SheetSelectionChange", "WindowActivate", "WindowDeactivate", "BeforeSave", "AfterSave",
            "BeforeClose", "BeforePrint", "NewSheet", "SheetActivate", "SheetDeactivate", "SheetBeforeDoubleClick", "SheetBeforeRightClick", "Activate",
            "Deactivate", "SheetFollowHyperlink",
        ],
    ),
    ("_Chart", "ChartEvents", &["Activate", "Deactivate", "Select", "Resize"]),
    ("_QueryTable", "RefreshEvents", &["BeforeRefresh", "AfterRefresh"]),
    ("_Worksheet", "DocEvents", &["Change", "Calculate", "SelectionChange", "Activate", "Deactivate", "BeforeDoubleClick", "BeforeRightClick", "FollowHyperlink"]),
];

/// Whether `event` waits for its handlers, which can cancel what follows it.
pub fn asks(event: &str) -> bool {
    event.contains("Before")
}

/// Runs a command of an add-in at once: `(add-in, command)`.
pub type RunNow = Rc<dyn Fn(&str, &str) -> Result<(), String>>;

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
    /// Whether the program can run a command at once.
    can_ask: Cell<bool>,
    /// The answer to the event that asks now.
    pub(crate) cancel: Cell<bool>,
}

impl AddinObjects {
    /// Say whether the program can run a command at once, for the events that ask whether to go on.
    pub fn can_ask(&self, can: bool) {
        self.listeners.can_ask.set(can);
    }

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
        let found = found.filter(|(_, event)| !asks(event) || self.listeners.can_ask.get());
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

    /// Keep the event for each add-in that listens to it. Answers their commands.
    fn tell(&self, source: &ObjectRef, interface: &str, event: &str, args: Vec<Argument>) -> Vec<(String, String)> {
        let mut told = Vec::new();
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
            let due = (one.addin.clone(), one.command.clone());
            if !told.contains(&due) {
                told.push(due);
            }
            waiting.push_back(Told { addin: one.addin.clone(), command: one.command.clone(), number: one.number, event: one.event, args });
        }
        told
    }

    /// Run the commands of an event that asks. `cancel` is what the add-ins have said until now.
    fn ask(&self, commands: Vec<(String, String)>, run: &RunNow, cancel: &mut bool) -> Result<(), AutoError> {
        let mut failed = Ok(());
        for (addin, command) in commands {
            let running = self.listeners.running.replace(addin.clone());
            let outer = self.listeners.cancel.replace(*cancel);
            if let Err(why) = run(&addin, &command) {
                failed = failed.and(Err(AutoError::excel(1004, format!("{addin}: {command}: {why}"))));
            }
            *cancel = self.listeners.cancel.replace(outer);
            self.listeners.running.replace(running);
        }
        failed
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
    now: Option<RunNow>,
}

impl AddinEvents {
    /// `on` ends it: a session's observer cannot be taken off when the session is out of reach. `now` runs the command
    /// of an event that asks, on the workbook that the event is of.
    pub fn new(objects: Rc<AddinObjects>, model: Weak<dyn ObjectModel>, on: Rc<Cell<bool>>, now: Option<RunNow>) -> Self {
        Self { objects, model, on, now }
    }

    /// Tell the add-ins that listen, and answer their commands.
    fn told(&self, source: &ObjectRef, interface: &str, event: &str, args: &[AutoValue]) -> Vec<(String, String)> {
        let Some(model) = self.model.upgrade() else { return Vec::new() };
        let args: Vec<_> = args
            .iter()
            .map(|value| match value {
                AutoValue::Object(object) => Argument::Object(Rc::new(object.clone())),
                value => Argument::Value(value.clone()),
            })
            .collect();
        let commands = if self.on.get() { self.objects.tell(source, interface, event, args.clone()) } else { Vec::new() };
        for argument in args {
            if let Argument::Object(object) = argument {
                let_go(model.as_ref(), object);
            }
        }
        commands
    }
}

impl EventSource for AddinEvents {
    fn raise(&self, source: &ObjectRef, interface: &str, event: &str, args: &[AutoValue]) -> Result<(), AutoError> {
        self.told(source, interface, event, args);
        Ok(())
    }

    fn raise_with_cancel(
        &self,
        source: &ObjectRef,
        interface: &str,
        event: &str,
        args: &[AutoValue],
        cancel: &mut bool,
    ) -> Result<(), AutoError> {
        let mut arguments = args.to_vec();
        arguments.push(AutoValue::Bool(*cancel));
        let commands = self.told(source, interface, event, &arguments);
        self.now.as_ref().map_or(Ok(()), |now| self.objects.ask(commands, now, cancel))
    }
}
