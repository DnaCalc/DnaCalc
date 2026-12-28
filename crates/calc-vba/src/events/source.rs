//! Document event sources backed by `calc_object_model::ObjectModel` (dc-piw0.5).
//!
//! Each `EventSource` wraps an `ObjectRef` (`_Worksheet` or `_Workbook`) as a service-backed
//! `calcvba_host_api::HostObject` using the real descriptor IID and an `EventHub` validating
//! real Excel `DocEvents` / `WorkbookEvents` DISPIDs.
use crate::dialog::{DialogCall, DialogQuestion, DialogReply, Exchange};
use crate::OwnedSession;
use crate::{invocation_model, projection};
use calc_func::value::{CalcValue, ReferenceLike};
use calc_object_model::{AutoError, ObjectModel, ObjectRef};
use calc_object_model::policy::Unavailable;
use calcvba_host_api as api;
use std::{
    cell::RefCell,
    rc::Rc,
};

/// Borrowed only while a synchronous standalone handler runs (tests and `load_office_project`).
/// Workbook hosts lend their `HostSession` directly through `WorkbookAutomation::with_event_session`.
pub trait EventReadContext {
    fn read_reference(&self, reference: &ReferenceLike) -> Result<CalcValue, String>;
    fn resolve_reference(&self, _text: &str) -> Result<ReferenceLike, String> {
        Err("Range lookup without a mutable application owner is not modelled".into())
    }
    fn write_reference(&self, _reference: &ReferenceLike, _value: CalcValue) -> Result<(), String> {
        Err("Range writes without a mutable application owner is not modelled".into())
    }
    fn calculate(&self, _command: super::CalculationCommand) -> Result<(), String> {
        Err("calculation without a mutable application owner is not modelled".into())
    }
    fn events_enabled(&self) -> Result<bool, String> {
        Err("EnableEvents without a mutable application owner is not modelled".into())
    }
    fn set_events_enabled(&self, _enabled: bool) -> Result<(), String> {
        Err("EnableEvents without a mutable application owner is not modelled".into())
    }
}

scoped_tls_hkt::scoped_thread_local!(static EVENT_SCOPE: for<'a> (
    Option<&'a (dyn EventReadContext + 'a)>, u64, &'a RefCell<Option<EventRefusal>>
));

enum EventRefusal {
    NotModelled(String),
    Unavailable { facility: Unavailable, member: String },
}

thread_local! {
    /// Object-model members the execution policy denied since the last run of a procedure,
    /// whether or not the VBA caller caught the error.
    static OBJECT_DENIALS: RefCell<Vec<(String, String)>> = const { RefCell::new(Vec::new()) };
    /// What the running procedure asked for that is not modelled, each once and in the order asked,
    /// whether or not the VBA caller caught the error.
    static MISSING: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    /// The last call of one of DNA Calc's own objects that failed.
    static LAST_FAILURE: RefCell<Option<String>> = const { RefCell::new(None) };
}

thread_local! {
    static RUN_DEPTH: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

pub(crate) fn record_object_denial(capability: &str, subject: String) {
    OBJECT_DENIALS.with(|d| d.borrow_mut().push((capability.to_owned(), subject)));
}

pub(crate) fn callback_active() -> bool {
    EVENT_SCOPE.is_set()
}

pub(crate) fn lease_is_active(expected: u64) -> bool {
    EVENT_SCOPE.is_set()
        && crate::runtime::spreadsheet::event_view_active()
        && EVENT_SCOPE.with(|(_, current, _)| current == expected)
}

/// Everything not modelled that the last [`LoadedProject::run_procedure_recorded`] asked for. Inside another
/// run it is empty: the outermost run tells it all.
pub fn take_missing() -> Vec<String> {
    if RUN_DEPTH.with(std::cell::Cell::get) == 0 { MISSING.with(RefCell::take) } else { Vec::new() }
}

/// The last call of one of DNA Calc's own objects that failed in the procedure that ran, whether or not VBA caught
/// its error: the object, the member, plain arguments and the error.
pub fn take_last_failure() -> Option<String> {
    LAST_FAILURE.take()
}

pub(crate) fn record_failure(call: String) {
    LAST_FAILURE.set(Some(call));
}

pub(crate) fn record_event_refusal(reason: String) {
    if RUN_DEPTH.with(std::cell::Cell::get) > 0 {
        MISSING.with(|missing| {
            let mut missing = missing.borrow_mut();
            // A loop may ask for names without end.
            if missing.len() < 100 && !missing.contains(&reason) {
                missing.push(reason.clone());
            }
        });
    }
    record_refusal(EventRefusal::NotModelled(reason));
}

pub(crate) fn record_event_unavailable(facility: Unavailable, member: String) {
    record_refusal(EventRefusal::Unavailable { facility, member });
}

fn record_refusal(reason: EventRefusal) {
    if EVENT_SCOPE.is_set() {
        EVENT_SCOPE.with(|(_, _, refused)| {
            refused.borrow_mut().get_or_insert(reason);
        });
    }
}

pub(crate) fn with_event_read<T>(
    call: impl FnOnce(&dyn EventReadContext) -> Result<T, String>,
) -> Result<T, AutoError> {
    if !EVENT_SCOPE.is_set() || !crate::runtime::spreadsheet::event_view_active() {
        return Err(AutoError::not_modelled(
            "an application command outside its admitted document event",
            "dc-hsa5.12",
        ));
    }
    EVENT_SCOPE.with(|(context, _, _)| {
        let Some(context) = context else {
            return Err(AutoError::not_modelled(
                "standalone event read context is unavailable",
                "dc-hsa5.12",
            ));
        };
        call(context).map_err(|reason| AutoError::not_modelled(reason, "dc-hsa5.12"))
    })
}

/// An event handler that waits for the page, for the delivery that goes on with it.
pub(crate) struct PausedRaise {
    name: String,
    /// Which event of its delivery it handles.
    raise: usize,
    /// The handler itself, which goes on though its variable was set or cleared since it began, and the
    /// subscribers that are still to hear the event after it.
    handler: api::object::EventCallback,
    behind: Vec<u64>,
    lease: u64,
    refused: Option<EventRefusal>,
}

/// One delivery of a host event ([`LoadedProject::deliver_event`]), which raises one or more VBA events.
#[derive(Default)]
struct Delivery {
    raised: usize,
    /// The handler that waited and is still ahead. The events before its own are done.
    resumes: Option<PausedRaise>,
    /// A handler of its own events waits.
    paused: bool,
}

/// A procedure that a running one started with `Application.Run`, while it waits for the page.
pub(crate) struct PausedProcedure {
    bound: api::BoundProcedure,
    args: Vec<calcvba_runtime::Variant>,
}

thread_local! {
    /// The deliveries whose events may wait, innermost last. `None` marks a running handler, whose own events
    /// belong to their own delivery.
    static DELIVERIES: RefCell<Vec<Option<Delivery>>> = const { RefCell::new(Vec::new()) };
}

struct DeliveryScope;

impl DeliveryScope {
    fn enter(delivery: Option<Delivery>) -> Self {
        DELIVERIES.with_borrow_mut(|deliveries| deliveries.push(delivery));
        Self
    }
    /// The delivery of the event whose handler runs in the current scope.
    fn handled(use_it: impl FnOnce(&mut Delivery)) {
        DELIVERIES.with_borrow_mut(|deliveries| deliveries.iter_mut().rev().nth(1)?.as_mut().map(use_it));
    }
    fn current<T>(use_it: impl FnOnce(&mut Delivery) -> T) -> Option<T> {
        DELIVERIES.with_borrow_mut(|deliveries| deliveries.last_mut()?.as_mut().map(use_it))
    }
}

impl Drop for DeliveryScope {
    fn drop(&mut self) {
        DELIVERIES.with_borrow_mut(|deliveries| deliveries.pop());
    }
}

/// Whether the current delivery goes back to a handler that waited: what it checked on the way there held then.
pub fn resuming() -> bool {
    DeliveryScope::current(|delivery| delivery.resumes.is_some()).unwrap_or(false)
}

/// Where the events that no VBA run raised may wait: set by a host whose page answers prompts.
#[derive(Default)]
pub struct EventPage {
    pub answers: std::cell::Cell<bool>,
    /// The event that waits.
    pub waiting: RefCell<Option<PausedEvent>>,
}

/// The prompts of a host event no VBA run raised, while one of its handlers waits. Dropping it gives the handler up.
pub struct PausedEvent {
    session: Rc<OwnedSession>,
    exchange: RefCell<Exchange>,
}

impl PausedEvent {
    /// The question the handler waits at, once.
    pub fn question(&mut self) -> Option<DialogQuestion> {
        self.exchange.get_mut().question.take()
    }
    /// The VBA event whose handler waits.
    pub fn event(&self) -> String {
        self.exchange.borrow().handlers.last().map(|waited| waited.name.clone()).unwrap_or_default()
    }
    /// The answer, for the delivery that goes on.
    pub fn answer(&mut self, reply: DialogReply) {
        self.exchange.get_mut().reply = Some(reply);
    }
}

impl Drop for PausedEvent {
    fn drop(&mut self) {
        if !self.exchange.get_mut().handlers.is_empty() {
            api::Session::cancel_waiting(&*self.session);
            crate::calcforms::end_failed_run();
        }
    }
}

enum EventFailure {
    Runtime(String),
    Host(String),
}

impl EventFailure {
    fn message(self) -> String {
        match self {
            Self::Host(reason) | Self::Runtime(reason) => reason,
        }
    }
}

struct EventSpreadsheet;
impl crate::runtime::SpreadsheetContext for EventSpreadsheet {
    fn event_view(&self) -> bool {
        true
    }
    fn refuse(&self, reason: &'static str) -> String {
        record_event_refusal(reason.into());
        reason.into()
    }
    fn caller(&self) -> Option<crate::runtime::Range> {
        self.refuse("Application.Caller in a document event is not modelled");
        None
    }
    fn metadata(
        &self,
        _: crate::runtime::Range,
    ) -> Result<crate::runtime::RangeInfo, crate::runtime::ContextError> {
        Err(self
            .refuse("legacy Range metadata in a document event is not modelled")
            .into())
    }
    fn cell(
        &self,
        _: crate::runtime::Range,
        _: u32,
        _: u32,
    ) -> Result<crate::runtime::Range, crate::runtime::ContextError> {
        Err(self
            .refuse("legacy Range cells in a document event is not modelled")
            .into())
    }
    fn area(
        &self,
        _: crate::runtime::Range,
        _: u32,
    ) -> Result<crate::runtime::Range, crate::runtime::ContextError> {
        Err(self
            .refuse("legacy Range areas in a document event is not modelled")
            .into())
    }
    fn read_range(
        &self,
        _: crate::runtime::Range,
    ) -> Result<crate::runtime::Value, crate::runtime::ContextError> {
        Err(self
            .refuse("legacy Range reads in a document event is not modelled")
            .into())
    }
    fn worksheet_function(
        &self,
        _: &str,
        _: &[crate::runtime::Value],
    ) -> Result<crate::runtime::Value, crate::runtime::ContextError> {
        Err(self
            .refuse("WorksheetFunction callbacks in document events are not modelled")
            .into())
    }
    fn set_volatile(&self, _: bool) -> Result<(), crate::runtime::ContextError> {
        Ok(())
    }
}

pub struct EventSource {
    hub: Rc<projection::EventHub>,
    object: api::HostObject,
    model: Rc<dyn ObjectModel>,
    standalone: Option<Rc<invocation_model::InvocationModel>>,
    name: Option<Rc<RefCell<String>>>,
}

impl EventSource {
    /// Whether to raise the event: somebody hears it, or the delivery goes back to a handler of it. An
    /// event nobody hears keeps its place in the delivery, so that the later ones are found again.
    pub fn wants(&self, name: &str) -> bool {
        self.hub.has_callbacks(name) || DeliveryScope::current(|delivery| {
            let goes_back = delivery.resumes.as_ref().is_some_and(|waited| waited.raise == delivery.raised);
            delivery.raised += usize::from(!goes_back);
            goes_back
        }) == Some(true)
    }

    /// Deliver an event of the application. Its arguments come in this order: the `objects` it is about, the already
    /// acquired range `target`, a `flag` such as SaveAsUI, and Cancel, which the handlers read and set.
    pub fn application_event(
        &self,
        name: &str,
        objects: Vec<ObjectRef>,
        target: Option<ObjectRef>,
        flag: Option<bool>,
        cancel: Option<&mut bool>,
        max_steps: u64,
    ) -> Result<(), String> {
        let lease = next_lease();
        let wrap = |object, lease| api::Value::Object(Some(projection::wrap_object(self.model.clone(), object, lease)));
        let mut args: Vec<_> = objects.into_iter().map(|object| wrap(object, None)).collect();
        args.extend(target.map(|target| wrap(target, Some(lease))));
        args.extend(flag.map(api::Value::Boolean));
        match cancel {
            Some(cancel) => *cancel = self.cancellable_model(name, args, *cancel, max_steps, lease)?,
            None => self.raise(name, &mut args, None, max_steps, lease)?,
        }
        Ok(())
    }

    pub fn worksheet(name: &str) -> Self {
        Self::new_standalone("Worksheet", name)
    }

    pub fn workbook(name: &str) -> Self {
        Self::new_standalone("Workbook", name)
    }

    /// Construct a document event source backed directly by a host `ObjectModel`
    /// (`WorkbookAutomation`) for a workbook or worksheet `ObjectRef`.
    pub fn for_object(model: Rc<dyn ObjectModel>, target: ObjectRef) -> Result<Self, String> {
        let hub = projection::EventHub::new(&model, &target);
        let object = projection::wrap_object(model.clone(), target, None);
        Ok(Self {
            hub,
            object,
            model,
            standalone: None,
            name: None,
        })
    }

    /// The source of an object without a module of its own, a chart in a worksheet or a query table, when a `WithEvents` variable holds it.
    pub fn heard(model: Rc<dyn ObjectModel>, target: ObjectRef) -> Option<Self> {
        let hub = projection::EventHub::of(&model, &target)?;
        let object = projection::wrap_object(model.clone(), target, None);
        Some(Self { hub, object, model, standalone: None, name: None })
    }

    /// The objects of `model` that `WithEvents` variables hold.
    pub fn heard_objects(model: &Rc<dyn ObjectModel>) -> Vec<ObjectRef> {
        projection::EventHub::objects(model)
    }

    /// An event of an Office or editor object: the `objects` it is about, and what the handlers read and set after them.
    pub fn object_event(&self, name: &str, objects: Vec<ObjectRef>, flags: &mut [bool], max_steps: u64) -> Result<(), String> {
        let before = objects.len();
        let wrap = |object| api::Value::Object(Some(projection::wrap_object(self.model.clone(), object, None)));
        let mut args: Vec<_> = objects.into_iter().map(wrap).chain(flags.iter().map(|flag| api::Value::Boolean(*flag))).collect();
        self.raise(name, &mut args, None, max_steps, next_lease())?;
        for (flag, told) in flags.iter_mut().zip(&args[before..]) {
            if let api::Value::Boolean(set) = told {
                *flag = *set;
            }
        }
        Ok(())
    }

    /// `BeforeRefresh(Cancel)` of a query table: whether a handler set Cancel.
    pub fn before_refresh(&self, max_steps: u64) -> Result<bool, String> {
        self.cancellable_model("BeforeRefresh", Vec::new(), false, max_steps, next_lease())
    }

    /// `AfterRefresh(Success)` of a query table.
    pub fn after_refresh(&self, success: bool, max_steps: u64) -> Result<(), String> {
        self.raise("AfterRefresh", &mut [api::Value::Boolean(success)], None, max_steps, next_lease())
    }

    /// An event whose arguments are whole numbers, as those of a chart are.
    pub fn numbers_event(&self, name: &str, numbers: &[i32], max_steps: u64) -> Result<(), String> {
        let mut args: Vec<_> = numbers.iter().map(|number| api::Value::Variant(api::Variant::from_i32(*number))).collect();
        self.raise(name, &mut args, None, max_steps, next_lease())
    }

    fn new_standalone(interface: &str, name: &str) -> Self {
        let name_cell = Rc::new(RefCell::new(name.to_owned()));
        let standalone = Rc::new(invocation_model::InvocationModel::with_document_name(
            false,
            Some(name_cell.clone()),
        ));
        let target = invocation_model::standalone_document_object(interface);
        let model: Rc<dyn ObjectModel> = standalone.clone();
        let hub = projection::EventHub::new(&model, &target);
        let object = projection::wrap_object(model.clone(), target, None);
        Self {
            hub,
            object,
            model,
            standalone: Some(standalone),
            name: Some(name_cell),
        }
    }

    /// Refresh the standalone document identity without replacing its object or subscriptions.
    pub fn set_name(&self, name: &str) {
        if let Some(cell) = &self.name {
            *cell.borrow_mut() = name.to_owned();
        }
    }

    pub(super) fn object(&self) -> &api::HostObject {
        &self.object
    }

    pub fn subscription_count(&self) -> usize {
        self.hub.subscription_count()
    }

    pub fn open(&self, read: &dyn EventReadContext, max_steps: u64) -> Result<(), String> {
        self.raise("Open", &mut [], Some(read), max_steps, next_lease())
    }

    /// `Workbook_Open` against the attached host `ObjectModel` (no `EventReadContext` needed).
    pub fn open_model(&self, max_steps: u64) -> Result<(), String> {
        self.raise("Open", &mut [], None, max_steps, next_lease())
    }

    /// `Workbook_AddinInstall`: the workbook was installed as an add-in.
    pub fn addin_install(&self, read: &dyn EventReadContext, max_steps: u64) -> Result<(), String> {
        self.raise("AddinInstall", &mut [], Some(read), max_steps, next_lease())
    }

    pub fn addin_install_model(&self, max_steps: u64) -> Result<(), String> {
        self.raise("AddinInstall", &mut [], None, max_steps, next_lease())
    }

    /// `Workbook_AddinUninstall` against the attached host object model.
    pub fn addin_uninstall_model(&self, max_steps: u64) -> Result<(), String> {
        self.raise("AddinUninstall", &mut [], None, max_steps, next_lease())
    }

    pub fn change(
        &self,
        target: ReferenceLike,
        context: &dyn EventReadContext,
        max_steps: u64,
    ) -> Result<(), String> {
        let Some(standalone) = &self.standalone else {
            return Err("change(ReferenceLike) requires a standalone EventSource".into());
        };
        let lease = next_lease();
        let target_ref = standalone.register_event_range(target);
        let target_obj = projection::wrap_object(self.model.clone(), target_ref, Some(lease));
        self.raise(
            "Change",
            &mut [api::Value::Object(Some(target_obj))],
            Some(context),
            max_steps,
            lease,
        )
    }

    /// `Worksheet_Change` against the attached host `ObjectModel`, wrapping an already-acquired
    /// `Range` `ObjectRef` under a per-event lease.
    pub fn change_object(&self, target: ObjectRef, max_steps: u64) -> Result<(), String> {
        let lease = next_lease();
        let target_obj = projection::wrap_object(self.model.clone(), target, Some(lease));
        self.raise(
            "Change",
            &mut [api::Value::Object(Some(target_obj))],
            None,
            max_steps,
            lease,
        )
    }

    /// `Workbook_SheetChange(Sh, Target)` against the attached host `ObjectModel`: `sheet` is the
    /// worksheet `ObjectRef`, `target` the already-acquired `Range` `ObjectRef`.
    pub fn sheet_change_object(
        &self,
        sheet: ObjectRef,
        target: ObjectRef,
        max_steps: u64,
    ) -> Result<(), String> {
        self.raise_sheet_range("SheetChange", sheet, target, max_steps)
    }

    /// `Workbook_SheetSelectionChange(Sh, Target)`, as [`Self::sheet_change_object`].
    pub fn sheet_selection_change_object(
        &self,
        sheet: ObjectRef,
        target: ObjectRef,
        max_steps: u64,
    ) -> Result<(), String> {
        self.raise_sheet_range("SheetSelectionChange", sheet, target, max_steps)
    }

    fn raise_sheet_range(
        &self,
        name: &str,
        sheet: ObjectRef,
        target: ObjectRef,
        max_steps: u64,
    ) -> Result<(), String> {
        let lease = next_lease();
        let sheet_obj = projection::wrap_object(self.model.clone(), sheet, None);
        let target_obj = projection::wrap_object(self.model.clone(), target, Some(lease));
        self.raise(
            name,
            &mut [
                api::Value::Object(Some(sheet_obj)),
                api::Value::Object(Some(target_obj)),
            ],
            None,
            max_steps,
            lease,
        )
    }

    /// `Workbook_SheetCalculate(Sh)` against the attached host `ObjectModel`.
    pub fn sheet_calculate_object(&self, sheet: ObjectRef, max_steps: u64) -> Result<(), String> {
        let sheet_obj = projection::wrap_object(self.model.clone(), sheet, None);
        self.raise(
            "SheetCalculate",
            &mut [api::Value::Object(Some(sheet_obj))],
            None,
            max_steps,
            next_lease(),
        )
    }

    /// An argument-less document event (`Activate`, `Deactivate`) against the attached host model.
    pub fn plain_model(&self, name: &str, max_steps: u64) -> Result<(), String> {
        self.raise(name, &mut [], None, max_steps, next_lease())
    }

    /// An event whose one argument is a worksheet (`SheetActivate`, `SheetDeactivate`, `NewSheet`).
    pub fn sheet_event_object(&self, name: &str, sheet: ObjectRef, max_steps: u64) -> Result<(), String> {
        let sheet_obj = projection::wrap_object(self.model.clone(), sheet, None);
        self.raise(name, &mut [api::Value::Object(Some(sheet_obj))], None, max_steps, next_lease())
    }

    /// A document event whose only argument is a range, such as `Worksheet_SelectionChange`.
    pub fn range_event_object(&self, name: &str, target: ObjectRef, max_steps: u64) -> Result<(), String> {
        let lease = next_lease();
        let target_obj = projection::wrap_object(self.model.clone(), target, Some(lease));
        self.raise(name, &mut [api::Value::Object(Some(target_obj))], None, max_steps, lease)
    }

    /// `Workbook_AfterSave(Success)`.
    pub fn after_save_model(&self, success: bool, max_steps: u64) -> Result<(), String> {
        self.raise("AfterSave", &mut [api::Value::Boolean(success)], None, max_steps, next_lease())
    }

    /// `Workbook_BeforeClose(Cancel)`: whether the handler set Cancel.
    pub fn before_close_model(&self, max_steps: u64) -> Result<bool, String> {
        self.cancellable_model("BeforeClose", Vec::new(), false, max_steps, next_lease())
    }

    /// `Workbook_BeforePrint(Cancel)`: whether the handler cancelled printing.
    pub fn before_print_model(&self, max_steps: u64) -> Result<bool, String> {
        self.cancellable_model("BeforePrint", Vec::new(), false, max_steps, next_lease())
    }

    /// `Worksheet_BeforeDoubleClick` or, when `right`, `Worksheet_BeforeRightClick`, or its workbook counterpart, with the live
    /// Target.
    pub fn before_click_object(
        &self,
        right: bool,
        sheet: Option<ObjectRef>,
        target: ObjectRef,
        cancelled: bool,
        max_steps: u64,
    ) -> Result<bool, String> {
        let lease = next_lease();
        let name = Self::click_event(right, sheet.is_some());
        let mut args = Vec::new();
        if let Some(sheet) = sheet {
            let sheet_obj = projection::wrap_object(self.model.clone(), sheet, None);
            args.push(api::Value::Object(Some(sheet_obj)));
        }
        let target = projection::wrap_object(self.model.clone(), target, Some(lease));
        args.push(api::Value::Object(Some(target)));
        self.cancellable_model(name, args, cancelled, max_steps, lease)
    }

    /// `Worksheet_FollowHyperlink(Target)` or, with the sheet, `Workbook_SheetFollowHyperlink(Sh, Target)`.
    pub fn link_followed(&self, sheet: Option<ObjectRef>, link: ObjectRef, max_steps: u64) -> Result<(), String> {
        let name = if sheet.is_some() { "SheetFollowHyperlink" } else { "FollowHyperlink" };
        let mut args: Vec<_> = sheet.into_iter().chain([link])
            .map(|object| api::Value::Object(Some(projection::wrap_object(self.model.clone(), object, None))))
            .collect();
        self.raise(name, &mut args, None, max_steps, next_lease())
    }

    /// The name of the event of a double click, or of a right click: the worksheet's own, or the one for `any` worksheet.
    pub fn click_event(right: bool, any: bool) -> &'static str {
        match (right, any) {
            (false, false) => "BeforeDoubleClick",
            (false, true) => "SheetBeforeDoubleClick",
            (true, false) => "BeforeRightClick",
            (true, true) => "SheetBeforeRightClick",
        }
    }

    /// Whether the event has a handler.
    pub fn is_heard(&self, name: &str) -> bool {
        self.hub.has_callbacks(name)
    }

    fn cancellable_model(
        &self,
        name: &str,
        mut args: Vec<api::Value>,
        cancelled: bool,
        max_steps: u64,
        lease: u64,
    ) -> Result<bool, String> {
        args.push(api::Value::Boolean(cancelled));
        self.raise(name, &mut args, None, max_steps, lease)?;
        match args.pop() {
            Some(api::Value::Boolean(cancel)) => Ok(cancel),
            _ => Err(format!("invalid {name} Cancel writeback (dc-oxh8w.55)")),
        }
    }

    pub fn calculate(&self, context: &dyn EventReadContext, max_steps: u64) -> Result<(), String> {
        self.raise("Calculate", &mut [], Some(context), max_steps, next_lease())
    }

    pub fn calculate_model(&self, max_steps: u64) -> Result<(), String> {
        self.raise("Calculate", &mut [], None, max_steps, next_lease())
    }

    pub fn before_save(
        &self,
        save_as_ui: bool,
        context: &dyn EventReadContext,
        max_steps: u64,
    ) -> Result<bool, String> {
        self.before_save_with_confirmation(save_as_ui, context, max_steps, |_| false)
    }

    /// The desktop can acknowledge an unhandled VBA runtime error and continue
    /// the pending save. Read Cancel from the same invocation, without a retry.
    pub fn before_save_with_confirmation(
        &self,
        save_as_ui: bool,
        context: &dyn EventReadContext,
        max_steps: u64,
        confirm: impl FnOnce(&str) -> bool,
    ) -> Result<bool, String> {
        let mut args = [api::Value::Boolean(save_as_ui), api::Value::Boolean(false)];
        match self.raise_checked(
            "BeforeSave",
            &mut args,
            Some(context),
            max_steps,
            next_lease(),
        ) {
            Ok(()) => {}
            Err(EventFailure::Runtime(reason)) if confirm(&reason) => {}
            Err(error) => return Err(error.message()),
        }
        match args[1] {
            api::Value::Boolean(cancel) => Ok(cancel),
            _ => Err("invalid BeforeSave Cancel writeback (dc-hsa5.12)".into()),
        }
    }

    pub fn before_save_model(&self, save_as_ui: bool, max_steps: u64) -> Result<bool, String> {
        let mut args = [api::Value::Boolean(save_as_ui), api::Value::Boolean(false)];
        self.raise("BeforeSave", &mut args, None, max_steps, next_lease())?;
        match args[1] {
            api::Value::Boolean(cancel) => Ok(cancel),
            _ => Err("invalid BeforeSave Cancel writeback (dc-hsa5.12)".into()),
        }
    }

    fn raise(
        &self,
        name: &str,
        arguments: &mut [api::Value],
        context: Option<&dyn EventReadContext>,
        max_steps: u64,
        lease: u64,
    ) -> Result<(), String> {
        self.raise_checked(name, arguments, context, max_steps, lease)
            .map_err(EventFailure::message)
    }

    fn raise_checked(
        &self,
        name: &str,
        arguments: &mut [api::Value],
        context: Option<&dyn EventReadContext>,
        max_steps: u64,
        mut lease: u64,
    ) -> Result<(), EventFailure> {
        let mut waited = None;
        let raise = DeliveryScope::current(|delivery| {
            delivery.raised += 1;
            waited = delivery.resumes.take_if(|waited| waited.raise < delivery.raised);
            (delivery.raised - 1, delivery.resumes.is_some())
        });
        if let Some((_, true)) = raise {
            return Ok(());
        }
        // Its Target is valid under the lease it was raised with.
        if let Some(waited) = &waited {
            lease = waited.lease;
        }
        let may_wait = raise.map(|(raise, _)| raise)
            .filter(|_| crate::dialog::exchange(|_| ()).is_some())
            .filter(|_| !callback_active() || calcvba_hal::wait::allowed());
        let mut waiting = Waiting { raise: may_wait, waited };
        let _handler = DeliveryScope::enter(None);
        if callback_active() {
            match api::with_native_callback_context(|budget| {
                self.raise_in_context(name, arguments, context, budget, lease, true, &mut waiting)
            }) {
                Ok(result) => return result,
                Err(_) if RUN_DEPTH.with(|d| d.get() > 0) => {}
                Err(e) => {
                    return Err(EventFailure::Host(format!(
                        "nested event context (dc-hsa5.12): {e}"
                    )));
                }
            }
        }
        let mut budget = api::TypedContext {
            remaining_blocks: if waiting.raise.is_some() { crate::dialog::SLICE.min(max_steps) } else { max_steps },
        };
        self.raise_in_context(name, arguments, context, &mut budget, lease, false, &mut waiting)
    }

    #[allow(clippy::too_many_arguments)]
    fn raise_in_context(
        &self,
        name: &str,
        arguments: &mut [api::Value],
        context: Option<&dyn EventReadContext>,
        budget: &mut api::TypedContext,
        lease: u64,
        nested: bool,
        waiting: &mut Waiting,
    ) -> Result<(), EventFailure> {
        use calcvba_hal::wait;
        let (mut waited, ids, refused) = match waiting.waited.take() {
            Some(waited) => (Some(waited.handler), waited.behind, waited.refused),
            None => (None, self.hub.matching_ids(name), None),
        };
        let refused = RefCell::new(refused);
        let mut paused = None;
        let result = crate::runtime::spreadsheet::with_context(&EventSpreadsheet, || {
            EVENT_SCOPE.set((context, lease, &refused), || {
                api::with_native_call(budget, || {
                    let mut ids = ids.into_iter();
                    loop {
                        let how = if waited.is_some() { wait::Delivery::Resume } else { wait::Delivery::Start };
                        // Release the source table before entering user code. A reset/drop can
                        // unsubscribe a later callback; a newly subscribed callback waits for a new event.
                        let callback = match waited.take() {
                            Some(callback) => Some(callback),
                            None => match ids.next() {
                                Some(id) => self.hub.callback(id),
                                None => break,
                            },
                        };
                        if let Some(callback) = callback {
                            let delivery = waiting.raise.map(|_| wait::deliver(how));
                            let told = callback(arguments);
                            drop(delivery);
                            if waiting.raise.is_some() && wait::take_paused() {
                                paused = Some((callback, ids.collect()));
                                return Ok(());
                            }
                            told.map_err(|number| {
                                crate::runtime::Error::Backend(format!(
                                    "VBA {name} event failed ({number}, dc-hsa5.12)"
                                ))
                            })?;
                        }
                    }
                    if !nested {
                        crate::calcforms::settle(false).map_err(|fault| {
                            crate::runtime::Error::Backend(fault.description)
                        })?;
                    }
                    Ok(())
                })
            })
        })
        .map_err(|e| format!("{e} (dc-hsa5.12)"));
        if let (Some((handler, behind)), Some(raise)) = (paused, waiting.raise) {
            let refused = refused.into_inner();
            DeliveryScope::handled(|delivery| delivery.paused = true);
            crate::dialog::exchange(|exchange| {
                exchange.handlers.push(PausedRaise { name: name.to_owned(), raise, handler, behind, lease, refused });
            });
            return Err(EventFailure::Host(format!("VBA {name} waits for an answer")));
        }
        if result.is_err() && !nested {
            crate::calcforms::end_failed_run();
        }
        // Nested handlers leave the fatal fault on the shared context so the
        // triggering VBA call cannot catch it and continue. Only the outer event
        // boundary drains it before a later top-level event receives a new budget.
        let (fault, compile) = match api::take_unhandled_event_failure(budget) {
            Some(api::UnhandledEventFailure::Runtime(fault)) => (Some(fault), None),
            Some(api::UnhandledEventFailure::Compile(message)) => (None, Some(message)),
            None => (None, None),
        };
        if !nested && fault.as_ref().is_some_and(|fault| fault.number == RUN_ENDED) {
            return Ok(());
        }
        // CalcVBA supplies the VBA source for runtime faults. Budget exhaustion
        // and backend failures have no VBA source. Nested faults still abort
        // the triggering call and the outer handler owns the decision.
        let runtime_error = !nested && fault.as_ref().is_some_and(|fault| fault.source.is_some());
        let fault_reason = fault.as_ref().map(|fault| {
            format!(
                "VBA {name} event failed ({}: {}{}, dc-hsa5.12)",
                fault.number,
                fault.description,
                fault
                    .source
                    .as_ref()
                    .map(|source| format!(" [{source}]"))
                    .unwrap_or_default(),
            )
        });
        // A procedure compiles when it is first called: its handler's failure is the compiler's message.
        let fault_reason = fault_reason.or_else(|| {
            compile.as_ref().map(|message| format!("VBA {name} event does not compile: {message} (dc-hsa5.12)"))
        });
        if nested && let Some(failure) = fault.map(api::UnhandledEventFailure::Runtime)
            .or_else(|| compile.map(api::UnhandledEventFailure::Compile))
        {
            api::publish_unhandled_event_failure(budget, failure);
        }
        match (refused.into_inner(), fault_reason) {
            (Some(EventRefusal::NotModelled(reason)), _) => Err(format!("{reason} (dc-hsa5.12)")),
            (Some(EventRefusal::Unavailable { facility, member }), _) => {
                Err(AutoError::NotAvailableHere {
                    capability: facility.capability,
                    route: facility.route,
                    subject: member,
                }.description())
            }
            (None, Some(reason)) if runtime_error => return Err(EventFailure::Runtime(reason)),
            (None, Some(reason)) => Err(reason),
            (None, None) => result,
        }
        .map_err(EventFailure::Host)
    }
}

/// How one raise may wait: its place in the delivery when it may, and the handler that waited before.
struct Waiting {
    raise: Option<usize>,
    waited: Option<PausedRaise>,
}

/// One argument of a procedure a host runs by name.
#[derive(Clone, Debug, PartialEq)]
pub enum ProcedureArg {
    Empty,
    /// An omitted optional argument (`IsMissing` is True for a Variant parameter).
    Missing,
    Bool(bool),
    Number(f64),
    /// A whole number that a `Variant` parameter gets as an Integer, as one written in a macro's name.
    Integer(i16),
    Text(String),
    /// What `Application.Run` hands on ([`Handover`](crate::run_values::Handover)).
    Held(crate::run_values::HeldValue),
}

/// A number in the declared numeric type of its parameter.
fn shaped_number(argument: &ProcedureArg, ty: api::Type) -> calcvba_runtime::Variant {
    use calcvba_runtime::Variant;
    let n = &match argument {
        ProcedureArg::Integer(n) => f64::from(*n),
        ProcedureArg::Number(n) => *n,
        _ => 0.0,
    };
    match ty {
        api::Type::Long if n.fract() == 0.0 && n.abs() <= f64::from(i32::MAX) => {
            Variant::from_i32(*n as i32)
        }
        api::Type::Integer if n.fract() == 0.0 && n.abs() <= f64::from(i16::MAX) => {
            Variant::from_i16(*n as i16)
        }
        api::Type::Byte if n.fract() == 0.0 && (0.0..=255.0).contains(n) => {
            Variant::from_u8(*n as u8)
        }
        api::Type::Single => Variant::from_f32(*n as f32),
        api::Type::Date => Variant::from_date_f64(*n),
        api::Type::Currency if (n * 10_000.0).abs() < 9.0e18 => {
            Variant::from_currency_scaled_i64((n * 10_000.0).round() as i64)
        }
        _ => Variant::from_f64(*n),
    }
}

/// What a procedure a host ran by name returned.
#[derive(Clone, Debug, PartialEq)]
pub enum ProcedureResult {
    /// A Sub, or a Function that returned Empty.
    Empty,
    Bool(bool),
    Number(f64),
    Text(String),
    /// A value of another kind (an error value, an object, an array): its VBA type name.
    Other(String),
}

/// Why a procedure run by name did not return.
#[derive(Clone, Debug, PartialEq)]
pub enum ProcedureError {
    /// No Sub or Function of that module and name (or the name is ambiguous).
    Unknown(String),
    /// More or fewer arguments than the procedure takes.
    Arguments,
    /// A VBA run-time error that reached the caller (after any `On Error` handling).
    Runtime { number: i32, description: String, source: String },
    /// A host member the run needed is not modelled; the owning work package follows.
    Refused(String),
    /// An object-model call reached a facility absent on the current host.
    NotAvailableHere { facility: Unavailable, member: String },
    Budget,
    /// `End` ended the run: the procedure gives no value, and the project's variables are reset.
    Ended,
    Backend(String),
    /// Not an end: the nested procedure waits for the page, and the call that started it is made again.
    Waiting,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProcedureKind {
    Sub,
    Function,
}

/// One declared parameter of a catalogued procedure.
#[derive(Clone, Debug, PartialEq)]
pub struct ProcedureParameter {
    pub name: String,
    pub optional: bool,
    pub by_ref: bool,
    pub param_array: bool,
    pub kind: ParameterKind,
}

/// What a declared parameter type accepts from a host-supplied scalar argument.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParameterKind {
    /// Byte, Integer, Long, Single, Double, Currency, Date (LongLong and Decimal take no fixture).
    Number,
    Boolean,
    /// String, including fixed-length strings.
    Text,
    Variant,
    /// An object, array, record or procedure type: no scalar argument fits it.
    Other,
}

impl ParameterKind {
    fn of(ty: &api::Type) -> Self {
        use api::Type as T;
        match ty {
            T::Variant => Self::Variant,
            T::Boolean => Self::Boolean,
            T::Byte | T::Integer | T::Long | T::Single | T::Double | T::Currency | T::Date => {
                Self::Number
            }
            T::String | T::FixedString(_) => Self::Text,
            _ => Self::Other,
        }
    }
}

impl ProcedureEntry {
    fn from_host(procedure: &api::Procedure) -> Option<Self> {
        let kind = match procedure.kind {
            api::ProcedureKind::Sub => ProcedureKind::Sub,
            api::ProcedureKind::Function => ProcedureKind::Function,
            _ => return None,
        };
        Some(Self {
            module: procedure.module.clone(),
            name: procedure.name.clone(),
            kind,
            public: procedure.visibility == api::Visibility::Public,
            parameters: procedure
                .parameters
                .iter()
                .map(|parameter| ProcedureParameter {
                    name: parameter.name.clone(),
                    optional: parameter.optional,
                    by_ref: parameter.by_ref,
                    param_array: parameter.param_array,
                    kind: ParameterKind::of(&parameter.ty),
                })
                .collect(),
        })
    }

    /// The documented argument fixture for this entry's required parameters: Number 1, Boolean
    /// True, Text "1" and Variant Number 1; optional parameters stay omitted. `None` when a
    /// required parameter is a ParamArray, object, array or record (no scalar fits it).
    pub fn argument_fixture(&self) -> Option<Vec<ProcedureArg>> {
        let mut arguments = Vec::new();
        for parameter in &self.parameters {
            if parameter.optional && !parameter.param_array {
                break;
            }
            if parameter.param_array {
                return None;
            }
            arguments.push(match parameter.kind {
                ParameterKind::Number | ParameterKind::Variant => ProcedureArg::Number(1.0),
                ParameterKind::Boolean => ProcedureArg::Bool(true),
                ParameterKind::Text => ProcedureArg::Text("1".into()),
                ParameterKind::Other => return None,
            });
        }
        Some(arguments)
    }
}

/// One Sub or Function of the project, as its catalogue lists it.
#[derive(Clone, Debug, PartialEq)]
pub struct ProcedureEntry {
    pub module: String,
    pub name: String,
    pub kind: ProcedureKind,
    pub public: bool,
    pub parameters: Vec<ProcedureParameter>,
}

impl ProcedureEntry {
    /// Whether the procedure can be called with that many arguments, leaving out the optional ones at the end.
    pub fn takes(&self, arguments: usize) -> bool {
        let variadic = self.parameters.last().is_some_and(|parameter| parameter.param_array);
        (variadic || arguments <= self.parameters.len())
            && self.parameters.iter().skip(arguments).all(|parameter| parameter.optional || parameter.param_array)
    }
}

impl super::LoadedProject {
    /// Subs and Functions in the project's procedural modules.
    pub fn procedures(&self) -> Vec<ProcedureEntry> {
        api::Session::procedures(&*self.session)
            .iter()
            .filter_map(ProcedureEntry::from_host)
            .collect()
    }

    /// Public Subs and Functions callable through an attached document's code name.
    pub fn document_procedures(&self) -> impl Iterator<Item = ProcedureEntry> + '_ {
        api::Session::document_procedures(&*self.session)
            .iter()
            .filter_map(ProcedureEntry::from_host)
    }
    /// Run the public Sub or Function `module.name` once, in a command context: the host's
    /// workbook model is live (`Range`, `Application`, `ThisWorkbook`), as it is for a document
    /// event. Not an event: no handler is raised by the call itself.
    pub fn run_procedure(
        &self,
        module: &str,
        name: &str,
        arguments: &[ProcedureArg],
        max_steps: u64,
    ) -> Result<ProcedureResult, ProcedureError> {
        self.run_procedure_recorded(module, name, arguments, max_steps).0
    }

    /// [`run_procedure`](Self::run_procedure) with the object-model members the policy denied
    /// during the call, as `(capability, descriptor member)`, caught by VBA or not.
    pub fn run_procedure_recorded(
        &self,
        module: &str,
        name: &str,
        arguments: &[ProcedureArg],
        max_steps: u64,
    ) -> (Result<ProcedureResult, ProcedureError>, Vec<(String, String)>) {
        self.run_with_arguments(module, name, None, arguments, max_steps, false)
    }

    /// Run a host callback with a live Automation object as its first argument.
    /// The host supplies the model and identity. The VBA caller receives a service-backed
    /// object exposing the descriptor interface.
    pub fn run_object_callback(
        &self,
        module: &str,
        name: &str,
        model: &Rc<dyn ObjectModel>,
        target: ObjectRef,
        arguments: &[ProcedureArg],
        max_steps: u64,
    ) -> Result<ProcedureResult, ProcedureError> {
        let object = projection::wrap_object(model.clone(), target, None);
        let argument = calcvba_runtime::Variant::from_object_ref(object.object_ref());
        self.run_with_arguments(module, name, Some(argument), arguments, max_steps, false).0
    }

    /// Call a public host getter. A Sub returns its final ByRef argument and a
    /// Function returns its result.
    pub fn run_object_getter(
        &self,
        module: &str,
        name: &str,
        model: &Rc<dyn ObjectModel>,
        target: ObjectRef,
        arguments: &[ProcedureArg],
        max_steps: u64,
    ) -> Result<ProcedureResult, ProcedureError> {
        let object = projection::wrap_object(model.clone(), target, None);
        let argument = calcvba_runtime::Variant::from_object_ref(object.object_ref());
        self.run_with_arguments(module, name, Some(argument), arguments, max_steps, true).0
    }

    fn identity(&self) -> usize {
        Rc::as_ptr(&self.session).addr()
    }

    /// Deliver one host event through `call`, which raises its VBA events. A handler of theirs may wait for an
    /// answer (`true`): the delivery is then made again with `resumes`, and goes on from that handler. Events of a
    /// macro wait with its run, and others in `page`.
    pub fn deliver_event<T>(
        &self,
        resumes: bool,
        page: &EventPage,
        max_steps: u64,
        call: impl FnOnce() -> T,
    ) -> (T, bool) {
        let deliver = |call: &mut dyn FnMut()| {
            let resumes = crate::dialog::exchange(|exchange| if resumes { exchange.handlers.pop() } else { None }).flatten();
            let _scope = DeliveryScope::enter(Some(Delivery { resumes, ..Delivery::default() }));
            call();
            DeliveryScope::current(|delivery| delivery.paused) == Some(true)
        };
        let mut call = Some(call);
        let mut result = None;
        let mut once = || result = call.take().map(|call| call());
        let paused = match crate::dialog::exchange(|exchange| exchange.project) {
            Some(project) if project == self.identity() => {
                let paused = deliver(&mut once);
                if paused && callback_active() {
                    crate::dialog::exchange(|exchange| exchange.event_waits = true);
                }
                paused
            }
            None if page.answers.get() && !callback_active() => {
                let event = page.waiting.take().unwrap_or_else(|| PausedEvent {
                    session: self.session.clone(),
                    exchange: RefCell::new(Exchange { project: self.identity(), ..Exchange::default() }),
                });
                let paused = Exchange::slice(&event.exchange, max_steps, || deliver(&mut once));
                if paused {
                    page.waiting.replace(Some(event));
                } else if resumes {
                    // Nothing of the handler is left, unless its event no longer reached it.
                    api::Session::cancel_waiting(&*self.session);
                }
                paused
            }
            // Another project's run: its page cannot keep this one's handler.
            _ => {
                let _scope = DeliveryScope::enter(None);
                once();
                false
            }
        };
        (result.expect("the event was delivered"), paused)
    }

    /// [`run_procedure_recorded`](Self::run_procedure_recorded) for a caller that can answer the
    /// procedure's prompts later: at one the run is paused, and the caller gets the question.
    pub fn run_procedure_waiting(
        &self,
        module: &str,
        name: &str,
        arguments: &[ProcedureArg],
        max_steps: u64,
    ) -> RunProgress {
        self.run_waiting(module, name, arguments, max_steps, false)
    }

    /// Let the modeless CalcForms forms of this project activate, take the input their windows have, and draw
    /// themselves. Their code may wait as a macro does. `None` for a project without such forms.
    pub fn serve_forms(&self, max_steps: u64) -> Option<RunProgress> {
        let module = crate::calcforms::LIFETIME_MODULE;
        api::Session::procedures(&*self.session).iter().find(|procedure| procedure.module == module)?;
        Some(self.run_waiting(module, "CalcFormsHostSettle", &[ProcedureArg::Bool(true)], max_steps, true))
    }

    /// Give the controls on the sheet of `module` one input of the person: its kind and arguments, separated by
    /// tabs, with places in points from the sheet's corner. Their code may wait as a macro does.
    pub fn sheet_controls_input(&self, module: &str, input: &str, max_steps: u64) -> RunProgress {
        let arguments = [ProcedureArg::Text(module.into()), ProcedureArg::Text(input.into())];
        self.run_waiting(crate::calcforms::SHEET_CONTROLS_MODULE, crate::calcforms::TURN_SHEET_CONTROLS, &arguments, max_steps, false)
    }

    /// The same input where no page is: a dialog gets the answers that the caller holds, or is refused.
    pub fn sheet_controls_input_recorded(&self, module: &str, input: &str, max_steps: u64) -> (Result<ProcedureResult, ProcedureError>, Vec<(String, String)>) {
        let arguments = [ProcedureArg::Text(module.into()), ProcedureArg::Text(input.into())];
        self.run_procedure_recorded(crate::calcforms::SHEET_CONTROLS_MODULE, crate::calcforms::TURN_SHEET_CONTROLS, &arguments, max_steps)
    }

    fn run_waiting(
        &self,
        module: &str,
        name: &str,
        arguments: &[ProcedureArg],
        max_steps: u64,
        serves_forms: bool,
    ) -> RunProgress {
        let call = match self.prepare_call(module, name, None, arguments, false) {
            Ok(call) => call,
            Err(error) => {
                return RunProgress::Finished(FinishedRun {
                    result: Err(error),
                    denials: Vec::new(),
                    missing: Vec::new(),
                    dialogs: Vec::new(),
                });
            }
        };
        let run = PausedRun {
            session: self.session.clone(),
            lease: next_lease(),
            max_steps,
            serves_forms,
            callbacks: api::TypedContext { remaining_blocks: max_steps },
            refused: RefCell::default(),
            host_refused: None,
            denials: Vec::new(),
            missing: Vec::new(),
            exchange: RefCell::new(Exchange { project: self.identity(), ..Exchange::default() }),
            waiting: false,
        };
        run.slice(|session| api::Session::call_bound_waiting(session, &call.bound, &call.args, crate::dialog::SLICE))
    }

    /// Go on with the procedure that `Application.Run` started and that waited, when the call that is made
    /// again started it. It may wait once more ([`ProcedureError::Waiting`]).
    pub fn resume_procedure(&self, max_steps: u64) -> Option<Result<ProcedureResult, ProcedureError>> {
        use calcvba_hal::wait;
        if !wait::repeated() || crate::dialog::exchange(|exchange| exchange.project) != Some(self.identity()) {
            return None;
        }
        let PausedProcedure { bound, args } = crate::dialog::exchange(|exchange| exchange.procedures.pop()).flatten()?;
        let _ = wait::take_repeated();
        let (result, _) = self.nest(max_steps, |_| {
            match self.call_nested(wait::Delivery::Resume, &bound, &args) {
                None => Err(ProcedureError::Waiting),
                Some(Ok(value)) => finish_call(&self.session, Ok(value), None, None),
                Some(Err(error)) => Err(map_error(error)),
            }
        });
        Some(result)
    }

    /// Run a procedure on the run of this project that is waiting for the host. `None` when it waits for the page:
    /// the host call that started it then fails, and is made again ([`Self::resume_procedure`]).
    fn call_nested(
        &self,
        how: calcvba_hal::wait::Delivery,
        bound: &api::BoundProcedure,
        args: &[calcvba_runtime::Variant],
    ) -> Option<Result<calcvba_runtime::Variant, api::Error>> {
        use calcvba_hal::wait;
        let may_wait = wait::allowed()
            && crate::dialog::exchange(|exchange| exchange.project) == Some(self.identity());
        let delivery = may_wait.then(|| wait::deliver(how));
        let result = api::Session::call_bound_reentrant(&*self.session, bound, args);
        drop(delivery);
        if !may_wait || !wait::take_paused() {
            return Some(result);
        }
        assert!(wait::request(), "a procedure waits only where its call can");
        crate::dialog::exchange(|exchange| {
            exchange.procedures.push(PausedProcedure { bound: bound.clone(), args: args.to_vec() });
            exchange.results.push(None);
        });
        None
    }

    fn run_with_arguments(
        &self,
        module: &str,
        name: &str,
        leading: Option<calcvba_runtime::Variant>,
        arguments: &[ProcedureArg],
        max_steps: u64,
        getter: bool,
    ) -> (Result<ProcedureResult, ProcedureError>, Vec<(String, String)>) {
        self.nest(max_steps, |nested| self.run_inner(module, name, leading, arguments, max_steps, nested, getter))
    }

    /// Make a call that may be nested in another (`Application.Run` from a procedure), which `call` is told. A nested
    /// one leaves its denials in the log for the outermost to return.
    fn nest(
        &self,
        max_steps: u64,
        call: impl FnOnce(bool) -> Result<ProcedureResult, ProcedureError>,
    ) -> (Result<ProcedureResult, ProcedureError>, Vec<(String, String)>) {
        let depth = RUN_DEPTH.with(|d| d.replace(d.get() + 1));
        let start = if depth == 0 {
            OBJECT_DENIALS.with(|d| d.borrow_mut().clear());
            MISSING.with(|missing| missing.borrow_mut().clear());
            LAST_FAILURE.take();
            0
        } else {
            OBJECT_DENIALS.with(|d| d.borrow().len())
        };
        let result = call(depth > 0);
        let waits = matches!(result, Err(ProcedureError::Waiting));
        let result = if depth == 0 && !waits { end_run(result, max_steps) } else { result };
        RUN_DEPTH.with(|d| d.set(depth));
        let denials = OBJECT_DENIALS.with(|d| {
            if depth == 0 {
                std::mem::take(&mut *d.borrow_mut())
            } else {
                d.borrow()[start..].to_vec()
            }
        });
        (result, denials)
    }

    /// Bind `module.name` and shape its arguments: the bound procedure, its parameters without a
    /// getter's output, and that output.
    fn prepare_call(
        &self,
        module: &str,
        name: &str,
        leading: Option<calcvba_runtime::Variant>,
        arguments: &[ProcedureArg],
        getter: bool,
    ) -> Result<PreparedCall<'_>, ProcedureError> {
        use calcvba_runtime::Variant;
        let named = |visibility: api::Visibility| {
            api::Session::procedures(&*self.session)
                .iter()
                .chain(api::Session::document_procedures(&*self.session))
                .find(|p| {
                    p.visibility == visibility
                        && matches!(p.kind, api::ProcedureKind::Sub | api::ProcedureKind::Function)
                        && p.module.eq_ignore_ascii_case(module)
                        && p.name.eq_ignore_ascii_case(name)
                })
        };
        let public = named(api::Visibility::Public);
        let procedure = public
            .or_else(|| named(api::Visibility::Private))
            .ok_or_else(|| ProcedureError::Unknown(format!("{module}.{name}")))?;
        let bound = if public.is_some() {
            api::Session::bind(&*self.session, module, name, procedure.kind)
        } else {
            api::Session::bind_private(&*self.session, module, name, procedure.kind)
        }
        .map_err(map_error)?;
        let parameters = procedure.parameters.as_slice();
        let (output, parameters) = if getter && procedure.kind == api::ProcedureKind::Sub {
            let (output, inputs) = parameters.split_last().ok_or(ProcedureError::Arguments)?;
            if !output.by_ref || output.param_array {
                return Err(ProcedureError::Arguments);
            }
            (Some(output), inputs)
        } else {
            (None, parameters)
        };
        let scalar_start = usize::from(leading.is_some());
        let fixed = parameters.len() - usize::from(parameters.last().is_some_and(|p| p.param_array));
        if fixed == parameters.len() && arguments.len() + scalar_start > parameters.len() {
            return Err(ProcedureError::Arguments);
        }
        // An optional slot can be omitted in the middle of the argument list.
        let default = |p: &api::Parameter| {
            if !p.optional || p.param_array {
                return Err(ProcedureError::Arguments);
            }
            Ok(p.default.clone().unwrap_or_else(|| Variant::from_error_code(-2147352572)))
        };
        let mut args: Vec<Variant> = leading.into_iter().collect();
        let scalars = arguments
            .iter()
            .zip(parameters[..fixed].get(scalar_start..).unwrap_or_default())
            .map(|(a, parameter)| Ok(match a {
                ProcedureArg::Empty => Variant::empty(),
                ProcedureArg::Missing => return default(parameter),
                ProcedureArg::Bool(b) => Variant::from_bool(*b),
                ProcedureArg::Integer(n) if parameter.ty == api::Type::Variant => Variant::from_i16(*n),
                // A number takes the declared numeric type, as VBA's own call coerces it.
                ProcedureArg::Number(_) | ProcedureArg::Integer(_) => shaped_number(a, parameter.ty.clone()),
                ProcedureArg::Text(t) => Variant::from_string(t.as_str()),
                ProcedureArg::Held(value) => converted(&value.0, parameter)?,
            }))
            .collect::<Result<Vec<_>, _>>()?;
        args.extend(scalars);
        for parameter in parameters[..fixed].iter().skip(args.len()) {
            args.push(default(parameter)?);
        }
        if fixed < parameters.len() {
            let rest = arguments.iter().skip(fixed.saturating_sub(scalar_start)).map(|given| match given {
                ProcedureArg::Empty => Variant::empty(),
                ProcedureArg::Missing => Variant::from_error_code(-2147352572),
                ProcedureArg::Bool(b) => Variant::from_bool(*b),
                ProcedureArg::Integer(n) => Variant::from_i16(*n),
                ProcedureArg::Number(n) => Variant::from_f64(*n),
                ProcedureArg::Text(text) => Variant::from_string(text.as_str()),
                ProcedureArg::Held(value) => value.0.clone(),
            });
            args.push(Variant::from_safearray(calcvba_runtime::safe_array::SafeArray::from_variants(rest.collect())));
        }
        Ok(PreparedCall { bound, parameters, output, args })
    }

    fn run_inner(
        &self,
        module: &str,
        name: &str,
        leading: Option<calcvba_runtime::Variant>,
        arguments: &[ProcedureArg],
        max_steps: u64,
        nested: bool,
        getter: bool,
    ) -> Result<ProcedureResult, ProcedureError> {
        let PreparedCall { bound, parameters, output, args } =
            self.prepare_call(module, name, leading, arguments, getter)?;
        let refused = RefCell::new(None);
        let lease = next_lease();
        let failure: RefCell<Option<api::Error>> = RefCell::new(None);
        // `Application.Run` from a running procedure runs on that run: inside its spreadsheet
        // context and refusal scope, with the budget it has left. With no run active on this
        // thread it is the ordinary top-level call.
        let outcome = if let Some(output) = output {
            let call = || {
                EVENT_SCOPE.set((None, lease, &refused), || {
                    call_getter(&*self.session, &bound, parameters, &output.ty, &args, max_steps)
                        .map_err(|error| {
                            *failure.borrow_mut() = Some(error);
                            crate::runtime::Error::Backend(String::new())
                        })
                })
            };
            crate::runtime::spreadsheet::with_context(&EventSpreadsheet, call)
        } else {
            let Some(reentrant) = self.call_nested(calcvba_hal::wait::Delivery::Start, &bound, &args) else {
                return Err(ProcedureError::Waiting);
            };
            match reentrant {
                Err(api::Error::Reentry) => {
                    // No procedure of this session is running further up this thread: a top-level call.
                    // Nested inside another session's run (a macro of another workbook), the spreadsheet
                    // context of that run is already in place.
                    let call = || {
                        EVENT_SCOPE.set((None, lease, &refused), || {
                            // The pinned dynamic entry has no typed context. Share one
                            // allowance across provider callbacks for this whole macro.
                            let mut callbacks = api::TypedContext { remaining_blocks: max_steps };
                            api::with_native_call(&mut callbacks, || {
                                api::Session::call_bound(&*self.session, &bound, &args, max_steps)
                            }).map_err(|e| {
                                *failure.borrow_mut() = Some(e);
                                crate::runtime::Error::Backend(String::new())
                            })
                        })
                    };
                    if nested {
                        call()
                    } else {
                        crate::runtime::spreadsheet::with_context(&EventSpreadsheet, call)
                    }
                }
                other => other.map_err(|e| {
                    *failure.borrow_mut() = Some(e);
                    crate::runtime::Error::Backend(String::new())
                }),
            }
        };
        finish_call(&self.session, outcome, refused.into_inner(), failure.into_inner())
    }
}


/// The value for a parameter of a declared type, converted as VBA's own call does it. A `Variant` parameter takes the
/// value of `Application.Run` with its own kind.
fn converted(value: &calcvba_runtime::Variant, parameter: &api::Parameter) -> Result<calcvba_runtime::Variant, ProcedureError> {
    use api::Type as T;
    use calcvba_runtime::VarType as V;
    let target = match parameter.ty {
        T::Byte => V::Byte,
        T::Integer => V::Integer,
        T::Long => V::Long,
        T::Single => V::Single,
        T::Double => V::Double,
        T::Currency => V::Currency,
        T::Date => V::Date,
        T::Boolean => V::Boolean,
        T::String | T::FixedString(_) => V::String,
        T::Variant => return Ok(value.clone()),
        // An object or an array is taken as it is, and nothing else is one.
        _ if matches!(value.vtype(), V::Object | V::ArrayVariant | V::Record) => return Ok(value.clone()),
        _ => return Err(raised(13, "Type mismatch")),
    };
    let to = calcvba_runtime::coerce::coerce_to;
    // Some pairs go by way of a Double.
    let answer = to(value, target).or_else(|why| match to(value, V::Double) {
        Ok(number) if target == V::Boolean => Ok(calcvba_runtime::Variant::from_bool(number.as_f64() != Some(0.0))),
        Ok(number) if target == V::Date => Ok(calcvba_runtime::Variant::from_date_f64(number.as_f64().unwrap_or(0.0))),
        // A number's text is rounded and checked against the type's limits.
        Ok(number) => to(&number, V::String).and_then(|text| to(&text, target)),
        Err(_) => Err(why),
    });
    answer.map_err(|why| if why.contains("error: 6") { raised(6, "Overflow") } else { raised(13, "Type mismatch") })
}

fn raised(number: i32, description: &str) -> ProcedureError {
    ProcedureError::Runtime { number, description: description.into(), source: "VBAProject".into() }
}

/// The result of a finished call: a refusal wins over whatever VBA made of it.
fn finish_call(
    session: &OwnedSession,
    outcome: Result<calcvba_runtime::Variant, crate::runtime::Error>,
    refused: Option<EventRefusal>,
    failure: Option<api::Error>,
) -> Result<ProcedureResult, ProcedureError> {
    if let Some(refusal) = refused {
        return Err(match refusal {
            EventRefusal::NotModelled(reason) => ProcedureError::Refused(reason),
            EventRefusal::Unavailable { facility, member } => {
                ProcedureError::NotAvailableHere { facility, member }
            }
        });
    }
    let value = match outcome {
        Ok(value) => value,
        Err(other) => {
            return Err(match failure {
                Some(error) => map_error(error),
                None => ProcedureError::Backend(other.to_string()),
            });
        }
    };
    if let Some(tag) = value.observation_tag() {
        session.record_observation_tag(tag);
    }
    crate::run_values::ended(&value);
    Ok(match value.vtype() {
        calcvba_runtime::VarType::Empty => ProcedureResult::Empty,
        calcvba_runtime::VarType::Boolean => {
            ProcedureResult::Bool(value.as_bool().unwrap_or(false))
        }
        calcvba_runtime::VarType::String => {
            ProcedureResult::Text(value.as_bstr().map(|s| s.to_string()).unwrap_or_default())
        }
        calcvba_runtime::VarType::Byte => {
            ProcedureResult::Number(f64::from(value.as_u8().unwrap_or(0)))
        }
        calcvba_runtime::VarType::Integer => {
            ProcedureResult::Number(f64::from(value.as_i16().unwrap_or(0)))
        }
        calcvba_runtime::VarType::Long => {
            ProcedureResult::Number(f64::from(value.as_i32().unwrap_or(0)))
        }
        other => match value.as_f64() {
            Some(n) if !matches!(other, calcvba_runtime::VarType::Error) => {
                ProcedureResult::Number(n)
            }
            _ => ProcedureResult::Other(format!("{other:?}")),
        },
    })
}

struct PreparedCall<'a> {
    bound: api::BoundProcedure,
    parameters: &'a [api::Parameter],
    output: Option<&'a api::Parameter>,
    args: Vec<calcvba_runtime::Variant>,
}

/// A finished [`LoadedProject::run_procedure_waiting`].
#[derive(Debug)]
pub struct FinishedRun {
    pub result: Result<ProcedureResult, ProcedureError>,
    /// Object-model members the policy denied, as `run_procedure_recorded` returns them.
    pub denials: Vec<(String, String)>,
    /// Everything not modelled that the run asked for ([`take_missing`]).
    pub missing: Vec<String>,
    /// Every dialog the run reached.
    pub dialogs: Vec<DialogCall>,
}

pub enum RunProgress {
    Finished(FinishedRun),
    /// The run waits at this prompt.
    Waiting(DialogQuestion, PausedRun),
}

/// A run paused at a prompt: its VBA frames, object lease, refusals and denials so far. No other
/// procedure of its project runs until it goes on. Dropping it gives the run up: none of its code
/// runs any more.
pub struct PausedRun {
    session: Rc<OwnedSession>,
    lease: u64,
    max_steps: u64,
    /// It serves the modeless forms itself, so its end leaves them alone.
    serves_forms: bool,
    callbacks: api::TypedContext,
    refused: RefCell<Option<EventRefusal>>,
    /// The first refusal the spreadsheet context recorded, which decides the outcome.
    host_refused: Option<crate::runtime::Error>,
    denials: Vec<(String, String)>,
    missing: Vec<String>,
    exchange: RefCell<Exchange>,
    waiting: bool,
}

impl PausedRun {
    /// Answer the prompt and go on to the next one or to the end.
    pub fn answer(mut self, reply: DialogReply) -> RunProgress {
        self.waiting = false;
        self.exchange.get_mut().reply = Some(reply);
        self.slice(|session| api::Session::resume_waiting(session))
    }

    fn slice(
        mut self,
        call: impl FnOnce(&OwnedSession) -> Result<api::CallProgress, api::Error>,
    ) -> RunProgress {
        let depth = RUN_DEPTH.with(|d| d.replace(d.get() + 1));
        let outer = OBJECT_DENIALS.with(|d| d.replace(std::mem::take(&mut self.denials)));
        let outer_missing = MISSING.with(|missing| missing.replace(std::mem::take(&mut self.missing)));
        let mut progress = None;
        self.callbacks.remaining_blocks = self.max_steps;
        let context = Exchange::slice(&self.exchange, self.max_steps, || {
            crate::runtime::spreadsheet::with_context(&EventSpreadsheet, || {
                EVENT_SCOPE.set((None, self.lease, &self.refused), || {
                    progress = Some(api::with_native_call(&mut self.callbacks, || call(&self.session)));
                });
                Ok(())
            })
        });
        if let Err(refusal) = context {
            self.host_refused.get_or_insert(refusal);
        }
        let progress = progress.expect("the call ran");
        let finished = match progress {
            Ok(api::CallProgress::Waiting) => None,
            Ok(api::CallProgress::Returned(value)) => Some((Ok(value), None)),
            Err(error) => Some((Err(crate::runtime::Error::Backend(String::new())), Some(error))),
        };
        let result = finished.map(|(outcome, failure)| {
            let (outcome, failure) = match self.host_refused.take() {
                Some(refusal) => (Err(refusal), failure),
                None => (outcome, failure),
            };
            let result = finish_call(&self.session, outcome, self.refused.take(), failure);
            if depth == 0 && !(self.serves_forms && result.is_ok()) { end_run(result, self.max_steps) } else { result }
        });
        RUN_DEPTH.with(|d| d.set(depth));
        self.denials = OBJECT_DENIALS.with(|d| d.replace(outer));
        self.missing = MISSING.with(|missing| missing.replace(outer_missing));
        match result {
            Some(result) => RunProgress::Finished(FinishedRun {
                result,
                denials: std::mem::take(&mut self.denials),
                missing: std::mem::take(&mut self.missing),
                dialogs: std::mem::take(&mut self.exchange.get_mut().calls),
            }),
            None => {
                self.waiting = true;
                let question = self.exchange.get_mut().question.take().expect("a parked run has a question");
                RunProgress::Waiting(question, self)
            }
        }
    }
}

impl Drop for PausedRun {
    fn drop(&mut self) {
        if std::mem::take(&mut self.waiting) {
            api::Session::cancel_waiting(&*self.session);
            crate::calcforms::end_failed_run();
        }
    }
}

/// The end of an outermost run: a finished one serves the modeless forms it showed.
fn end_run(result: Result<ProcedureResult, ProcedureError>, max_steps: u64) -> Result<ProcedureResult, ProcedureError> {
    if result.is_err() {
        crate::calcforms::end_failed_run();
        return result;
    }
    crate::runtime::spreadsheet::with_context(&EventSpreadsheet, || {
        api::with_native_call(&mut api::TypedContext { remaining_blocks: max_steps }, || {
            crate::calcforms::settle(false).map_err(|error| crate::runtime::Error::Backend(error.description))
        })
    })
    .map_err(|error| ProcedureError::Refused(error.to_string()))
    .and(result)
}

/// Invoke a Sub getter with host storage for its ByRef result.
fn call_getter(
    session: &impl api::Session,
    bound: &api::BoundProcedure,
    parameters: &[api::Parameter],
    result: &api::Type,
    inputs: &[calcvba_runtime::Variant],
    max_steps: u64,
) -> Result<calcvba_runtime::Variant, api::Error> {
    use api::{Type, Value, ValueType};
    use calcvba_runtime::Variant;
    let mismatch = || api::Error::ArgumentMismatch;
    let mut args = parameters.iter().zip(inputs).map(|(parameter, value)| {
        Ok(match parameter.ty {
            Type::Variant => Value::Variant(value.clone()),
            Type::Object { .. } => {
                let object = value.as_object_ref().ok_or_else(mismatch)?;
                let object = api::HostObject::from_object_ref(&object).ok_or_else(mismatch)?;
                Value::Object(Some(object))
            }
            Type::String => Value::String(value.as_bstr().ok_or_else(mismatch)?),
            Type::Boolean => Value::Boolean(value.as_bool().ok_or_else(mismatch)?),
            Type::Long => Value::Long(value.as_i32().ok_or_else(mismatch)?),
            Type::Double => Value::Double(value.as_f64().ok_or_else(mismatch)?),
            _ => return Err(mismatch()),
        })
    }).collect::<Result<Vec<_>, _>>()?;
    args.push(match result {
        Type::Variant => Value::Variant(Variant::empty()),
        Type::String => Value::String("".into()),
        Type::Boolean => Value::Boolean(false),
        Type::Long => Value::Long(0),
        Type::Double => Value::Double(0.0),
        _ => return Err(mismatch()),
    });
    let carriers: Vec<_> = args.iter().map(Value::ty).collect();
    let bound = session.type_bound_values(bound, &carriers, ValueType::Void)?;
    session.call_values_with_writebacks(&bound, &mut args, &mut api::TypedContext {
        remaining_blocks: max_steps,
    })?;
    match args.pop() {
        Some(Value::Variant(value)) => Ok(value),
        Some(Value::String(value)) => Ok(Variant::from_string(value)),
        Some(Value::Boolean(value)) => Ok(Variant::from_bool(value)),
        Some(Value::Long(value)) => Ok(Variant::from_i32(value)),
        Some(Value::Double(value)) => Ok(Variant::from_f64(value)),
        _ => Err(mismatch()),
    }
}

/// What Excel gives the program that started a macro which `End` stopped.
pub const RUN_ENDED: i32 = 0x800A_9C68_u32 as i32;

/// Stops the VBA code that the current call came from, and what called that, as `End` does: no `On Error` sees it.
/// The run ends when the call returns. Nothing happens where no VBA code is running.
pub fn end_running_code() {
    let _ = api::with_native_callback_context(|context| {
        api::publish_unhandled_event_failure(context, api::UnhandledEventFailure::Runtime(api::TypedFault {
            number: RUN_ENDED,
            description: "The run has ended".into(),
            source: None,
            help_file: None,
            help_context: None,
        }));
    });
}

fn map_error(error: api::Error) -> ProcedureError {
    match error {
        api::Error::Runtime { number: RUN_ENDED, .. } => ProcedureError::Ended,
        api::Error::UnknownProcedure(name) => ProcedureError::Unknown(name),
        api::Error::ArgumentMismatch => ProcedureError::Arguments,
        api::Error::BudgetExceeded => ProcedureError::Budget,
        api::Error::Ended => ProcedureError::Ended,
        api::Error::Runtime { number, description, vba_source } => {
            ProcedureError::Runtime { number, description, source: vba_source }
        }
        other => ProcedureError::Backend(other.to_string()),
    }
}

fn next_lease() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_add(1))
        .expect("event read lease exhausted")
}
