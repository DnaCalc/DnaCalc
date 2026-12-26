//! Batch execution: ops run in order on the owner lane; the first failure stops the batch.
//! Earlier ops stay committed, later ones do not run (API_FACES.md 5.2).

use crate::OfficeEventBuffer;
use crate::map::{self, Operation};
use crate::wire::*;
use calc_object_model::{
    AutoError, AutoValue, Call, Descriptor, InvokeKind, ObjectKey, ObjectModel, ObjectRef,
};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeSet, HashMap};
use std::rc::Rc;

const OWNER: &str = "dc-17spk.5";

pub struct Executor<M: ObjectModel> {
    model: M,
    handles: RefCell<HashMap<(u64, u64), Handle>>,
    /// Batch ids already answered, the latest [`REMEMBERED`] of them: a repeated id is refused, never re-run. An
    /// add-in counts its batches, so an id before all of these was answered too.
    seen: RefCell<BTreeSet<u64>>,
    /// The next handle that this side gives, from the upper end of JavaScript's safe integers down.
    next: Cell<u64>,
    events: Option<Rc<OfficeEventBuffer>>,
}

const REMEMBERED: usize = 4096;
/// The most objects one add-in holds at a time.
const MOST_HANDLES: usize = 1_000_000;

struct Handle {
    object: Option<ObjectRef>,
    tracked: bool,
}

impl<M: ObjectModel> Executor<M> {
    pub fn new(model: M) -> Self {
        Executor {
            model,
            handles: Default::default(),
            seen: Default::default(),
            next: Cell::new((1 << 53) - 1),
            events: None,
        }
    }

    /// Attach the observer that delivers this connection's worksheet subscriptions.
    pub fn with_events(mut self, events: Rc<OfficeEventBuffer>) -> Self {
        self.events = Some(events);
        self
    }
    pub fn model(&self) -> &M {
        &self.model
    }
    pub fn live_handles(&self) -> usize {
        self.handles.borrow().len()
    }

    /// Handle a request from the Office add-in connection.
    pub fn handle(&self, request: &Request) -> Reply {
        match request {
            Request::AutomationBatch(batch) => Reply::AutomationBatch(self.run(batch)),
            Request::AutomationRelease(request) => {
                self.release(request.context);
                Reply::AutomationReleased
            }
        }
    }

    pub fn run(&self, request: &BatchRequest) -> BatchReply {
        match self.start(request, &|| false) {
            BatchProgress::Done(reply) => reply,
            BatchProgress::Waits(_) => unreachable!("nothing said that it waits"),
        }
    }

    /// Run a batch whose host may need an answer from outside. After an operation that failed, `waits` says
    /// whether that is why: the operation did nothing then, and runs again when the batch goes on.
    pub fn start(&self, request: &BatchRequest, waits: &dyn Fn() -> bool) -> BatchProgress {
        let mut reply = BatchReply {
            batch_id: request.batch_id,
            results: Vec::new(),
            error: None,
        };
        let new = {
            let mut seen = self.seen.borrow_mut();
            let forgotten = seen.len() >= REMEMBERED && seen.first().is_some_and(|first| request.batch_id < *first);
            let new = !forgotten && seen.insert(request.batch_id);
            if seen.len() > REMEMBERED {
                seen.pop_first();
            }
            new
        };
        if !new {
            reply.error = Some(error(
                "GeneralException",
                "batch id already used; batches are never replayed",
                None,
                0,
            ));
            return BatchProgress::Done(reply);
        }
        let request = request.clone();
        self.go_on(PausedBatch { request, reply }, waits)
    }

    pub fn go_on(&self, paused: PausedBatch, waits: &dyn Fn() -> bool) -> BatchProgress {
        let PausedBatch { request, mut reply } = paused;
        for (ordinal, op) in request.ops.iter().enumerate().skip(reply.results.len()) {
            match self.step(request.context, op) {
                Ok(mut result) => {
                    result.ordinal = ordinal;
                    reply.results.push(result);
                }
                Err(_) if waits() => return BatchProgress::Waits(PausedBatch { request, reply }),
                Err(mut failure) => {
                    failure.ordinal = ordinal;
                    reply.error = Some(failure);
                    break;
                }
            }
        }
        if request.final_release {
            self.release(request.context);
        }
        BatchProgress::Done(reply)
    }

    /// Release every untracked handle of `context` (end of `Excel.run`).
    pub fn release(&self, context: u64) {
        let mut gone = Vec::new();
        self.handles.borrow_mut().retain(|&(owner, _), handle| {
            let keep = owner != context || handle.tracked;
            if !keep {
                gone.extend(handle.object.take());
            }
            keep
        });
        gone.iter().for_each(|object| self.model.released(object));
    }

    fn object(&self, context: u64, handle: u64) -> Result<ObjectRef, BatchError> {
        self.handles
            .borrow()
            .get(&(context, handle))
            .ok_or_else(|| {
                error(
                    "InvalidObjectPath",
                    &format!("handle {handle} is not live"),
                    None,
                    0,
                )
            })?
            .object
            .clone()
            .ok_or_else(|| error("ItemNotFound", "the target is a null object", None, 0))
    }

    fn bind(&self, context: u64, handle: u64, object: Option<ObjectRef>) -> Result<(), BatchError> {
        let bound = self.handles.borrow().contains_key(&(context, handle));
        let full = self.handles.borrow().len() >= MOST_HANDLES;
        if bound || full {
            if let Some(object) = object {
                self.model.released(&object);
            }
            return Err(if bound {
                error("InvalidObjectPath", "the output handle is already bound", None, 0)
            } else {
                error("GeneralException", "the add-in holds too many objects", None, 0)
            });
        }
        self.handles.borrow_mut().insert((context, handle), Handle { object, tracked: false });
        Ok(())
    }

    fn step(&self, context: u64, op: &Op) -> Result<OpResult, BatchError> {
        let mut result = OpResult {
            ordinal: 0,
            loaded: Vec::new(),
            items: Vec::new(),
            null_object: false,
        };
        match op {
            Op::Root { name, out } => {
                let object = match name.as_str() {
                    "application" => self.model.application(),
                    "workbook" => {
                        let application = self.model.application();
                        let value = self.invoke_member(
                            &application,
                            "ActiveWorkbook",
                            &[InvokeKind::Get],
                            vec![],
                        );
                        self.model.released(&application);
                        self.as_object(value?)?
                    }
                    other => {
                        return Err(error(
                            "ApiNotFound",
                            &format!("context root {other} is not modelled"),
                            Some(OWNER),
                            0,
                        ));
                    }
                };
                self.bind(context, *out, Some(object))?;
            }
            Op::Get { target, name, out } => {
                let target = self.object(context, *target)?;
                let value = self.invoke(&target, name, Operation::Get, vec![])?;
                self.bind(context, *out, Some(self.as_object(value)?))?;
            }
            Op::Call {
                target,
                name,
                args,
                out,
            } => {
                let target = self.object(context, *target)?;
                let args = self.args(context, args)?;
                match self.invoke(&target, name, Operation::Call, args) {
                    Ok(value) => {
                        if name == "getUsedRangeOrNullObject" && self.discard_blank_range(&value)? {
                            if let Some(out) = out {
                                self.bind(context, *out, None)?;
                                result.null_object = true;
                            }
                        } else if let Some(out) = out {
                            let object = self.as_object(value)?;
                            self.bind(context, *out, Some(object))?;
                        } else if let AutoValue::Object(object) = value {
                            self.model.released(&object);
                        }
                    }
                    Err(failure)
                        if name == "getItemOrNullObject" && failure.code == "ItemNotFound" =>
                    {
                        if let Some(out) = out {
                            self.bind(context, *out, None)?;
                            result.null_object = true;
                        }
                    }
                    Err(failure) => return Err(failure),
                }
            }
            Op::Set {
                target,
                name,
                value,
            } => {
                let target = self.object(context, *target)?;
                let value = self.args(context, std::slice::from_ref(value))?;
                self.invoke(&target, name, Operation::Set, value)?;
            }
            Op::Load { target, props } => {
                let target = match self.object(context, *target) {
                    Ok(object) => Some(object),
                    Err(failure)
                        if failure.code == "ItemNotFound"
                            && (props.is_empty()
                                || props.iter().any(|prop| prop == "isNullObject")) =>
                    {
                        None
                    }
                    Err(failure) => return Err(failure),
                };
                let of_items: Vec<&str> = props
                    .iter()
                    .filter_map(|prop| prop.strip_prefix("items/"))
                    .collect();
                if let Some(target) = target
                    .as_ref()
                    .filter(|_| !of_items.is_empty() || props.iter().any(|prop| prop == "items"))
                {
                    result.items = self.items(context, target, &of_items)?;
                }
                for prop in props
                    .iter()
                    .filter(|prop| *prop != "items" && !prop.starts_with("items/"))
                {
                    if prop == "isNullObject" {
                        result.loaded.push((
                            prop.clone(),
                            WireValue::Bool {
                                v: target.is_none(),
                            },
                        ));
                        continue;
                    }
                    let Some(target) = &target else { continue };
                    let wire = self.load(context, target, prop)?;
                    result.loaded.push((prop.clone(), wire));
                }
            }
            Op::Track { target } | Op::Untrack { target } => {
                let mut handles = self.handles.borrow_mut();
                let handle = handles.get_mut(&(context, *target)).ok_or_else(|| {
                    error(
                        "InvalidObjectPath",
                        "the target handle is not live",
                        None,
                        0,
                    )
                })?;
                handle.tracked = matches!(op, Op::Track { .. });
            }
            Op::Subscribe {
                target,
                subscription,
                event,
            } => {
                let target = self.object(context, *target)?;
                let ObjectKey::Worksheet { sheet, .. } = target.key else {
                    return Err(error("InvalidArgument", "expected a worksheet", None, 0));
                };
                let events = self.events.as_ref().ok_or_else(|| {
                    error(
                        "ApiNotFound",
                        "the host has no worksheet event connection",
                        Some(OWNER),
                        0,
                    )
                })?;
                if !events.subscribe(*subscription, [sheet.slot(), sheet.generation()], *event) {
                    return Err(error(
                        "InvalidArgument",
                        "event subscription id already used",
                        None,
                        0,
                    ));
                }
            }
            Op::Unsubscribe { subscription } => {
                if let Some(events) = &self.events {
                    events.unsubscribe(*subscription);
                }
            }
        }
        Ok(result)
    }

    /// A property's value, as Office.js counts and spells it.
    fn load(&self, context: u64, target: &ObjectRef, prop: &str) -> Result<WireValue, BatchError> {
        let mapped = map::lookup(prop);
        let value = self.invoke(target, prop, Operation::Get, vec![])?;
        let value = if prop == "address" {
            self.sheet_address(target, value)?
        } else {
            value
        };
        let offset = mapped.map(|m| m.offset).unwrap_or(0);
        let value = match (&value, offset) {
            (AutoValue::I4(n), o) if o != 0 => AutoValue::I4(n.saturating_add(o)),
            (AutoValue::R8(n), o) if o != 0 => AutoValue::R8(n + f64::from(o)),
            _ => value,
        };
        Ok(self.to_wire(context, &value))
    }

    /// The members of a collection, each with a handle and the properties asked for.
    fn items(
        &self,
        context: u64,
        target: &ObjectRef,
        props: &[&str],
    ) -> Result<Vec<Item>, BatchError> {
        let count = match self.invoke(target, "count", Operation::Get, vec![])? {
            AutoValue::I4(count) => count,
            _ => {
                return Err(error(
                    "GeneralException",
                    "the collection has no count",
                    None,
                    0,
                ));
            }
        };
        (0..count)
            .map(|at| {
                let item = self.as_object(self.invoke(
                    target,
                    "getItemAt",
                    Operation::Call,
                    vec![AutoValue::I4(at)],
                )?)?;
                let WireValue::Object { h: handle } =
                    self.to_wire(context, &AutoValue::Object(item.clone()))
                else {
                    unreachable!("an object goes as a handle");
                };
                let loaded = props
                    .iter()
                    .map(|prop| Ok(((*prop).to_owned(), self.load(context, &item, prop)?)));
                Ok(Item {
                    handle,
                    loaded: loaded.collect::<Result<_, BatchError>>()?,
                })
            })
            .collect()
    }

    /// COM supplies A1 for an empty sheet. Release that range for the Office.js null-object
    /// form, and release an acquired range if the checks needed to classify it fail.
    fn discard_blank_range(&self, value: &AutoValue) -> Result<bool, BatchError> {
        let AutoValue::Object(range) = value else {
            return Ok(false);
        };
        let get = |name: &str| self.invoke_member(range, name, &[InvokeKind::Get], vec![]);
        let blank = (|| {
            Ok(matches!(get("Count")?, AutoValue::I4(1))
                && matches!(get("Value2")?, AutoValue::Empty)
                && get("Formula")?.as_text() == Some(String::new()))
        })();
        if !matches!(blank, Ok(false)) {
            self.model.released(range);
        }
        blank
    }

    fn sheet_address(&self, range: &ObjectRef, value: AutoValue) -> Result<AutoValue, BatchError> {
        let sheet =
            self.as_object(self.invoke_member(range, "Worksheet", &[InvokeKind::Get], vec![])?)?;
        let name = self.invoke_member(&sheet, "Name", &[InvokeKind::Get], vec![]);
        self.model.released(&sheet);
        let name = name?
            .as_text()
            .ok_or_else(|| error("GeneralException", "invalid sheet name", None, 0))?;
        let address = value
            .as_text()
            .ok_or_else(|| error("GeneralException", "invalid range address", None, 0))?;
        let qualifier = calc_fml::reference::format_sheet_qualifier(&name);
        Ok(AutoValue::text(&format!("{qualifier}!{address}")))
    }

    pub(crate) fn as_object(&self, value: AutoValue) -> Result<ObjectRef, BatchError> {
        match value {
            AutoValue::Object(object) => Ok(object),
            _ => Err(error(
                "GeneralException",
                "the member did not return an object",
                None,
                0,
            )),
        }
    }

    fn args(&self, context: u64, args: &[WireValue]) -> Result<Vec<AutoValue>, BatchError> {
        let lookup = |h: u64| self.object(context, h).ok();
        args.iter()
            .map(|a| from_wire(a, &lookup).map_err(|m| error("InvalidArgument", &m, None, 0)))
            .collect()
    }

    fn to_wire(&self, context: u64, value: &AutoValue) -> WireValue {
        let mut handles = self.handles.borrow_mut();
        to_wire(value, &mut |object| {
            let mut next = self.next.get();
            while handles.contains_key(&(context, next)) {
                next -= 1;
            }
            self.next.set(next - 1);
            handles.insert(
                (context, next),
                Handle {
                    object: Some(object.clone()),
                    tracked: false,
                },
            );
            next
        })
    }

    fn invoke(
        &self,
        target: &ObjectRef,
        office: &str,
        operation: Operation,
        args: Vec<AutoValue>,
    ) -> Result<AutoValue, BatchError> {
        let base = office.strip_suffix("OrNullObject").unwrap_or(office);
        if let Some(answer) = self.special(target, base, operation, &args) {
            return answer;
        }
        let Some(mapped) = map::lookup(base) else {
            return Err(error(
                "ApiNotFound",
                &format!("{office} is not modelled"),
                Some(OWNER),
                0,
            ));
        };
        if base == "add"
            && matches!(operation, Operation::Call)
            && matches!(
                Descriptor::get().ty(target.interface).name.as_str(),
                "Worksheets" | "Sheets"
            )
        {
            return self.add_sheet(target, args);
        }
        let args = if args.is_empty() {
            (mapped.preset)()
        } else {
            args
        };
        self.invoke_member(target, mapped.com, map::kinds(operation, mapped.com), args)
    }

    /// Office.js `worksheets.add(name)`: append a sheet, called `name` if there is one, and leave
    /// the active sheet alone. The name is applied as a second step, and a refused name removes
    /// the sheet again.
    fn add_sheet(&self, target: &ObjectRef, args: Vec<AutoValue>) -> Result<AutoValue, BatchError> {
        let active = self.as_object(self.active_sheet(target)?)?;
        let result = self.add_and_name(target, args);
        let restored = self.invoke_member(&active, "Activate", &[InvokeKind::Method], vec![]);
        self.model.released(&active);
        let sheet = result?;
        restored?;
        Ok(sheet)
    }

    fn add_and_name(
        &self,
        target: &ObjectRef,
        args: Vec<AutoValue>,
    ) -> Result<AutoValue, BatchError> {
        let count = self.invoke_member(target, "Count", &[InvokeKind::Get], vec![])?;
        let last =
            self.as_object(self.invoke_member(target, "Item", &[InvokeKind::Get], vec![count])?)?;
        let after = vec![AutoValue::Missing, AutoValue::Object(last.clone())];
        let added = self.invoke_member(target, "Add", &[InvokeKind::Method], after);
        self.model.released(&last);
        let added = added?;
        if args.is_empty() {
            return Ok(added);
        }
        let sheet = self.as_object(added.clone())?;
        if let Err(failure) = self.invoke_member(&sheet, "Name", &[InvokeKind::Put], args) {
            let _ = self.invoke_member(&sheet, "Delete", &[InvokeKind::Method], vec![]);
            self.model.released(&sheet);
            return Err(failure);
        }
        Ok(added)
    }

    pub(crate) fn invoke_member(
        &self,
        target: &ObjectRef,
        name: &str,
        kinds: &[InvokeKind],
        args: Vec<AutoValue>,
    ) -> Result<AutoValue, BatchError> {
        let descriptor = Descriptor::get();
        let found = kinds
            .iter()
            .find_map(|kind| descriptor.member(target.interface, name, *kind));
        let Some(member) = found else {
            return Err(error(
                "ApiNotFound",
                &format!(
                    "{name} is not modelled on {}",
                    descriptor.ty(target.interface).name
                ),
                Some(OWNER),
                0,
            ));
        };
        let call = Call {
            interface: target.interface,
            member,
            args,
            lcid: 0,
        };
        self.model.invoke(target, &call).map_err(|failure| {
            self.model.record_refusal(&failure);
            map_error(&failure)
        })
    }
}

impl<M: ObjectModel> Drop for Executor<M> {
    fn drop(&mut self) {
        for handle in self.handles.get_mut().values() {
            if let Some(object) = &handle.object {
                self.model.released(object);
            }
        }
    }
}

/// A batch at an operation that waits for an answer from outside.
pub struct PausedBatch {
    request: BatchRequest,
    reply: BatchReply,
}

pub enum BatchProgress {
    Done(BatchReply),
    Waits(PausedBatch),
}

pub(crate) fn error(code: &str, message: &str, owner: Option<&str>, ordinal: usize) -> BatchError {
    BatchError {
        code: code.into(),
        message: message.into(),
        owner: owner.map(Into::into),
        ordinal,
        committed: false,
        committed_revision: None,
    }
}

pub fn map_error(failure: &AutoError) -> BatchError {
    match failure {
        AutoError::NotModelled { owner, .. } => {
            error("ApiNotFound", &failure.description(), Some(owner), 0)
        }
        AutoError::Status(status) if *status == 0x8002_000Bu32 as i32 => {
            error("ItemNotFound", "the item was not found", None, 0)
        }
        AutoError::PolicyDenied { .. } => error("AccessDenied", &failure.description(), None, 0),
        AutoError::NotAvailableHere { .. } => {
            error("NotSupported", &failure.description(), None, 0)
        }
        AutoError::Excel { .. } | AutoError::Status(_) => {
            error("GeneralException", &failure.description(), None, 0)
        }
        AutoError::Disconnected => error("InvalidObjectPath", &failure.description(), None, 0),
        AutoError::AfterCommit { revision, cause } => BatchError {
            committed: true,
            committed_revision: Some(*revision),
            ..map_error(cause)
        },
    }
}
