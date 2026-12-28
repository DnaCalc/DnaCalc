//! The member dispatch every projection calls, and the registry profiles fill.

use crate::descriptor::{Descriptor, InterfaceId, InvokeKind, Member, Need};
use crate::object::ObjectRef;
use crate::value::AutoValue;
use std::collections::HashMap;

/// One call of a described member, as every projection presents it.
pub struct Call<'a> {
    /// Interface on which this member was resolved.
    pub interface: InterfaceId,
    /// Descriptor entry for the method or property invocation.
    pub member: &'a Member,
    /// The caller-supplied arguments in declared order ([`Member::arguments`]): `[lcid]` and
    /// `[out, retval]` are not included; an omitted optional argument is [`AutoValue::Missing`].
    /// For a property put, the assigned value is the last argument.
    pub args: Vec<AutoValue>,
    /// The `[lcid]` the client passed, or 0.
    pub lcid: u32,
}

impl<'a> Call<'a> {
    /// The same call with other arguments, for a member that does part of its work through another.
    pub fn with(&self, args: Vec<AutoValue>) -> Call<'a> {
        Call { interface: self.interface, member: self.member, args, lcid: self.lcid }
    }

    /// The same call of the newest form of a member that Excel extended. The type library keeps each older form under
    /// a name with underscores (`_SaveAs`, `__PrintOut`), and programs built against an older Excel still call it: their
    /// `Range.Sort` is `Range._Sort` here. The older forms lack only parameters at the end.
    pub fn newest(&self) -> Option<Call<'a>> {
        let name = self.member.name.strip_prefix('_')?.trim_start_matches('_');
        let member = Descriptor::get().member(self.interface, name, self.member.invoke)?;
        let mut args = self.args.clone();
        // A caller that gives every parameter, as COM does, gives those of the newest form too. The value of a put stays last.
        if self.member.invoke == InvokeKind::Method && args.len() == self.member.arguments().count() {
            args.resize(member.arguments().count(), AutoValue::Missing);
        }
        Some(Call { interface: self.interface, member, args, lcid: self.lcid })
    }
}

impl Call<'_> {
    /// Return an argument by zero-based call position, or Missing when the caller omitted it.
    pub fn arg(&self, index: usize) -> &AutoValue {
        self.args.get(index).unwrap_or(&AutoValue::Missing)
    }
    /// `Interface.Member` as refusals and coverage reports name it.
    pub fn label(&self) -> String {
        format!(
            "{}.{}",
            Descriptor::get().ty(self.interface).name,
            self.member.name
        )
    }
}

/// Why a call did not produce a value.
#[derive(Clone, Debug, PartialEq)]
pub enum AutoError {
    /// The descriptor lists the member but this profile does not implement it (or not for these
    /// arguments). Every route answers it the same way: a run-time error 1004 whose description
    /// names the member and its owning bead, and a typed refusal recorded on the calling formula
    /// when the call happens inside a worksheet invocation.
    NotModelled {
        /// Unsupported operation or member name.
        what: String,
        /// Tracker ID owning the unsupported behavior.
        owner: &'static str,
    },
    /// An error Excel itself raises for this call (number and description as Excel gives them,
    /// for example 1004 "needs a workbook: open in DNA Calc" in the values-only profile).
    Excel {
        /// Number reported to Automation clients.
        number: i32,
        /// Description reported with the error.
        description: String,
    },
    /// A capability request refused by the caller's execution policy.
    PolicyDenied {
        /// Stable key for the first capability requested by the call.
        capability: &'static str,
        /// Descriptor member that requested the capability.
        subject: String,
        /// Error number reported to the caller.
        number: i32,
    },
    /// The host profile cannot supply a facility required by this call.
    NotAvailableHere {
        /// The first unavailable facility.
        capability: Need,
        /// An alternative host when one is known.
        route: Option<&'static str>,
        /// The descriptor member that requested the facility.
        subject: String,
    },
    /// A COM status a projection passes through unchanged (E_INVALIDARG, DISP_E_TYPEMISMATCH, ...).
    Status(i32),
    /// The object's workbook or projection is gone (CO_E_OBJNOTCONNECTED on COM).
    Disconnected,
    /// The call reported a failure after committing an authored edit.
    AfterCommit {
        /// Authored revision published by the call.
        revision: u64,
        /// Error reported by the call.
        cause: Box<AutoError>,
    },
}

impl AutoError {
    /// Construct a typed refusal that records the unsupported operation and its owning bead.
    pub fn not_modelled(what: impl Into<String>, owner: &'static str) -> AutoError {
        AutoError::NotModelled {
            what: what.into(),
            owner,
        }
    }
    /// Construct an Excel Automation error with a number and description.
    pub fn excel(number: i32, description: impl Into<String>) -> AutoError {
        AutoError::Excel {
            number,
            description: description.into(),
        }
    }
    /// The Automation error number a client sees (VBA's `Err.Number`).
    pub fn number(&self) -> i32 {
        match self {
            AutoError::NotModelled { .. } => 1004,
            // Generic Automation failure until the member's unavailable-facility case is
            // measured in Excel (dc-2r0xe).
            AutoError::NotAvailableHere { .. } => 1004,
            AutoError::Excel { number, .. } | AutoError::PolicyDenied { number, .. } => *number,
            AutoError::Status(status) => *status,
            AutoError::Disconnected => 0x8004_0201u32 as i32,
            AutoError::AfterCommit { cause, .. } => cause.number(),
        }
    }
    /// Return the client-facing Automation error description.
    pub fn description(&self) -> String {
        match self {
            AutoError::NotModelled { what, owner } => {
                format!("DNA Calc does not model {what} yet ({owner})")
            }
            AutoError::Excel { description, .. } => description.clone(),
            AutoError::PolicyDenied {
                capability,
                subject,
                ..
            } => {
                format!("Execution policy denied {capability} for {subject}")
            }
            AutoError::NotAvailableHere { capability, route, subject } => {
                let capability = capability.key();
                match route {
                    Some(route) => format!("{capability} is not available here for {subject}. Use {route}."),
                    None => format!("{capability} is not available here for {subject}."),
                }
            }
            AutoError::Status(status) => format!("COM status {status:#x}"),
            AutoError::Disconnected => "the object is no longer connected".into(),
            AutoError::AfterCommit { cause, .. } => cause.description(),
        }
    }
}

/// The object model as a projection sees it. Implementations: `profile::values_only` (here),
/// `calc_host::automation::WorkbookAutomation` (DNA Calc), and the COM layer's composition with
/// its Office objects. A projection never answers a member itself.
pub trait ObjectModel {
    /// The Application object.
    fn application(&self) -> ObjectRef;
    /// Where the identities in this model's object keys hold: two models with the same one name the
    /// same workbook by the same key. A model on its own shares them with no other.
    fn identity_space(&self) -> usize {
        std::ptr::from_ref(self).cast::<()>() as usize
    }
    /// The application's legacy command bars, when provided by the host.
    fn command_bars(&self) -> Option<std::rc::Rc<crate::command_bars::CommandBars>> {
        None
    }
    /// Get an instance-specific property whose name is absent from the type library.
    fn get_dynamic_property(&self, _target: &ObjectRef, _name: &str) -> Option<Result<AutoValue, AutoError>> {
        None
    }
    /// The members `target` has beside those of its interface in the type library: properties of the host's own,
    /// which only a late-bound client reaches, by name.
    fn own_members(&self, _target: &ObjectRef) -> &'static [Member] {
        &[]
    }
    /// Perform `call` on `target`. An object result represents one acquisition. The projection
    /// releases it when its wrapper dies, or immediately if the result is discarded or cannot
    /// be wrapped; a borrowed object argument is not a new acquisition.
    fn invoke(&self, target: &ObjectRef, call: &Call<'_>) -> Result<AutoValue, AutoError>;
    /// Invoke a member for a VBA caller that can retain scalar observation tags.
    fn invoke_with_observation(
        &self,
        target: &ObjectRef,
        call: &Call<'_>,
    ) -> Result<(AutoValue, Option<std::num::NonZeroU32>), AutoError> {
        self.invoke(target, call).map(|value| (value, None))
    }
    /// Record a tagged value when it returns from VBA to the workbook host.
    fn record_observation_tag(&self, _tag: std::num::NonZeroU32) {}
    /// The arguments that the last member call changed, by their places: those a caller passed ByRef get them.
    fn take_changed_arguments(&self) -> Vec<(usize, AutoValue)> {
        Vec::new()
    }
    /// Whether code that the caller writes into the project of `workbook` runs there with every right, so that it may
    /// call libraries. `false` where the caller may not write any.
    fn runs_written_code(&self, _workbook: &ObjectRef) -> bool {
        false
    }
    /// Go on with the event the last member call raised, whose handler waited for an answer.
    fn resume_events(&self) {}
    /// The projection released its last wrapper of `target` (a Range releases its tracker slot).
    fn released(&self, _target: &ObjectRef) {}
    /// Record a refusal the projection is about to return, so a worksheet invocation that
    /// swallows the COM error still carries a typed refusal (AGENTS.md honesty rule 2).
    fn record_refusal(&self, _error: &AutoError) {}
}

/// A member implementation of a profile with context `C`.
pub type Handler<C> = fn(&C, &ObjectRef, &Call<'_>) -> Result<AutoValue, AutoError>;

/// The member table of one profile, keyed by the descriptor's identities. Registration names
/// members by `Interface.Member` text and fails for a name the descriptor does not hold, so a
/// typo is a startup panic in tests, never a silent gap.
pub struct Handlers<C> {
    table: HashMap<(InterfaceId, i32, InvokeKind), Handler<C>>,
}

impl<C> Default for Handlers<C> {
    fn default() -> Self {
        Handlers {
            table: HashMap::new(),
        }
    }
}

impl<C> Handlers<C> {
    /// Create an empty profile handler table.
    pub fn new() -> Self {
        Self::default()
    }
    /// Register `interface.member` for `kind`. Panics when the descriptor has no such member, or it has a handler.
    #[track_caller]
    pub fn on_in(&mut self, library: &str, interface: &str, member: &str, kind: InvokeKind, handler: Handler<C>) -> &mut Self {
        let descriptor = Descriptor::get();
        let id = descriptor.id_in(library, interface)
            .unwrap_or_else(|| panic!("object model: no interface {library}.{interface} in the descriptor")); // ubs:ignore - As `on`.
        let id = descriptor.default_interface(id);
        let found = descriptor.member(id, member, kind)
            .unwrap_or_else(|| panic!("object model: no {kind:?} {library}.{interface}.{member} in the descriptor")); // ubs:ignore - As `on`.
        // The second would hide the first without a word.
        let held = self.table.insert((id, found.dispid, kind), handler);
        assert!(held.is_none(), "object model: {kind:?} {interface}.{member} has two handlers"); // ubs:ignore - Static profile registration must fail at startup.
        self
    }
    /// Register one member of one interface.
    #[track_caller]
    pub fn on(
        &mut self,
        interface: &str,
        member: &str,
        kind: InvokeKind,
        handler: Handler<C>,
    ) -> &mut Self {
        let descriptor = Descriptor::get();
        let id = descriptor
            .id(interface)
            .unwrap_or_else(|| panic!("object model: no interface {interface} in the descriptor")); // ubs:ignore - Static profile registration must fail at startup on a descriptor typo.
        let id = descriptor.default_interface(id);
        let found = descriptor.member(id, member, kind).unwrap_or_else(|| {
            panic!("object model: no {kind:?} {interface}.{member} in the descriptor") // ubs:ignore - Static profile registration must fail at startup on a missing described member.
        });
        // The second would hide the first without a word.
        let held = self.table.insert((id, found.dispid, kind), handler);
        assert!(held.is_none(), "object model: {kind:?} {interface}.{member} has two handlers"); // ubs:ignore - Static profile registration must fail at startup.
        self
    }
    /// Find a handler for this interface, dispatch identifier and invocation kind.
    pub fn get(&self, interface: InterfaceId, member: &Member) -> Option<Handler<C>> {
        self.table
            .get(&(interface, member.dispid, member.invoke))
            .copied()
    }
    /// Run the registered handler, or answer the uniform refusal.
    pub fn dispatch(
        &self,
        context: &C,
        target: &ObjectRef,
        call: &Call<'_>,
        owner: &'static str,
    ) -> Result<AutoValue, AutoError> {
        match self.get(call.interface, call.member) {
            Some(handler) => handler(context, target, call),
            None => Err(AutoError::not_modelled(call.label(), owner)),
        }
    }
    /// Whether this table implements the member.
    pub fn implements(&self, interface: InterfaceId, member: &Member) -> bool {
        self.get(interface, member).is_some()
    }
    /// `Interface.Member (kind)` of every registered member, sorted: the coverage list.
    pub fn implemented(&self) -> Vec<String> {
        let descriptor = Descriptor::get();
        let mut names: Vec<String> = self
            .table
            .keys()
            .filter_map(|(id, dispid, kind)| {
                descriptor
                    .member_by_dispid(*id, *dispid, *kind)
                    .map(|m| format!("{}.{} ({kind:?})", descriptor.ty(*id).name, m.name))
            })
            .collect();
        for (id, ty) in descriptor.types() {
            for member in descriptor.members(id) {
                let call = Call { interface: id, member, args: Vec::new(), lcid: 0 };
                if !self.implements(id, member) && call.newest().is_some_and(|call| self.implements(id, call.member)) {
                    names.push(format!("{}.{} ({:?})", ty.name, member.name, member.invoke));
                }
            }
        }
        names.sort();
        names
    }

    /// Coverage against the complete layouts a COM projection can advertise. `inherited`
    /// holds a composed profile's fallback handlers. Counts are handlers, not a promise that
    /// every argument form or catalogue entry is modelled; conditional refusals remain typed.
    pub fn coverage(&self, profile: &str, inherited: &[String]) -> String {
        use std::collections::BTreeSet;
        let d = Descriptor::get();
        let names: BTreeSet<_> = self
            .implemented()
            .into_iter()
            .chain(inherited.iter().cloned())
            .collect();
        let mut rows = Vec::new();
        let (mut implemented, mut total) = (0, 0);
        for (id, ty) in d.types() {
            let Some(slots) = ty.vtable_slots else {
                continue;
            };
            if (7..slots).any(|slot| d.member_by_slot(id, slot).is_none()) {
                continue;
            }
            let members = d.members(id);
            let count = members
                .iter()
                .filter(|m| names.contains(&format!("{}.{} ({:?})", ty.name, m.name, m.invoke)))
                .count();
            implemented += count;
            total += members.len();
            rows.push(format!("{profile}: {} {count}/{}", ty.name, members.len()));
        }
        rows.sort();
        rows.push(format!("{profile}: TOTAL {implemented}/{total}"));
        rows.extend(
            names
                .into_iter()
                .map(|name| format!("{profile}: MEMBER {name}")),
        );
        rows.join("\n")
    }
}
