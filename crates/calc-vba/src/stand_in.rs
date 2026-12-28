//! What a macro calls on an object that a class of another project made: `Set t = Application.Run("Addin.xlam!NewThing")`.
//!
//! The macro holds the object itself, and CalcVBA asks for a stand-in when it calls one ([`calcvba_runtime::stand_in`]). Each
//! call of it is an `Application.Run` of a helper in the project that made the object, where `CallByName` does the rest. So a
//! call reaches another workbook, runs with its rights and may wait for the person just as a macro run by its name.
//!
//! A project that a macro changes goes on as it began, and what the macro wrote runs in a second project of the same workbook
//! ([`crate::calcforms`]). Those two are strangers to each other too.

use crate::events::{LoadedProject, ModuleKind, ProjectModule};
use calc_object_model::ObjectModel;
use calcvba_host_api::object::{
    DynamicArgument, DynamicMemberCall, DynamicMemberKind, EarlyMemberCall, EventCallback, EventDescriptor, EventSubscription,
    HostEnumerator, HostObjectServices, InterfaceId,
};
use calcvba_host_api::{self as api, HostObject};
use calcvba_runtime::{ObjectRef, ObjectRefExt, Variant, safe_array::SafeArray};
use std::cell::RefCell;
use std::rc::{Rc, Weak};

/// The module of the helpers.
pub(crate) const MODULE: &str = "CalcVbaObjects";
/// Before the number of the project in the name that `Application.Run` gets. No macro's name can begin with it.
const MARK: char = '\u{1}';

/// The arguments go through variables: a reference to an element of an array would send the whole project on CalcVBA's
/// slower way.
fn helpers() -> String {
    const MOST: usize = 10;
    let names = |count: usize| (0..count).map(|at| format!("A{at}")).collect::<Vec<_>>().join(", ");
    let mut source = String::from("\
Public Function CalcVbaCall(ByVal Target As Object, ByVal Name As String, ByVal Kind As Long, ByVal G As Variant) As Variant
    Dim Answer As Variant, Plain As Variant, Count As Long
");
    for at in 0..MOST {
        source += &format!("    Dim A{at} As Variant\n");
    }
    source += &format!("    Count = UBound(G) + 1\n    If Count > {MOST} Then Err.Raise 450\n");
    for at in 0..MOST {
        source += &format!("    If Count > {at} Then If IsObject(G({at})) Then Set A{at} = G({at}) Else A{at} = G({at})\n");
    }
    source += "    If Name <> \"\" Then\n        Select Case Count\n        Case 0: Answer = Array(CallByName(Target, Name, Kind))\n";
    for count in 1..=MOST {
        source += &format!("        Case {count}: Answer = Array(CallByName(Target, Name, Kind, {}))\n", names(count));
    }
    source += "        End Select
    ElseIf Kind = 4 Then
        Answer = Array(Empty)
        Select Case Count
        Case 1: Target = A0
        Case 2: Target(A0) = A1
        Case 3: Target(A0, A1) = A2
        Case Else: Err.Raise 450
        End Select
    Else
        Select Case Count
        Case 0
            Plain = Target
            Answer = Array(Plain)
        Case 1: Answer = Array(Target(A0))
        Case 2: Answer = Array(Target(A0, A1))
        Case Else: Err.Raise 450
        End Select
    End If
";
    source += &format!("    CalcVbaCall = Array(Answer(0), Array({}))\nEnd Function\n", names(MOST));
    source + ITEMS
}

const ITEMS: &str = "\
Public Function CalcVbaItems(ByVal Target As Object) As Variant
    Dim Items As New Collection, Item As Variant
    For Each Item In Target
        Items.Add Item
    Next Item
    Set CalcVbaItems = Items
End Function
";

thread_local! {
    /// The projects of this thread, with the object model that each one's `Application` is of.
    static PROJECTS: RefCell<Vec<(Weak<calcvba_host::OwnedSession>, Weak<dyn ObjectModel>)>> = const { RefCell::new(Vec::new()) };
    /// What [`module_member`] is asking for now, `None` for a call with arguments.
    static ASKED: RefCell<Vec<Option<String>>> = const { RefCell::new(Vec::new()) };
}

/// The module that a project of `modules` needs for the calls of others, where it has code that they can call.
pub fn helper_module(modules: &[ProjectModule]) -> Option<ProjectModule> {
    let holds_code = |source: &str| {
        let source = source.to_ascii_lowercase();
        ["sub ", "function ", "property ", "public "].iter().any(|word| source.contains(word))
    };
    let callable = modules.iter().any(|module| module.kind != ModuleKind::Standard && holds_code(&module.source));
    if !callable {
        return None;
    }
    let mut source = helpers() + "Public Function CalcVbaDocument(ByVal Name As String) As Object\nSelect Case LCase$(Name)\n";
    let documents = modules.iter().filter(|module| {
        matches!(module.kind, ModuleKind::Worksheet | ModuleKind::Chart | ModuleKind::Workbook) && holds_code(&module.source)
    });
    for module in documents {
        source += &format!("Case \"{}\": Set CalcVbaDocument = {}\n", module.name.to_lowercase(), module.name);
    }
    source += "End Select\nEnd Function\n";
    Some(ProjectModule { name: MODULE.into(), source: crate::calcforms::own_lines(&source), kind: ModuleKind::Standard })
}

/// The project that `name`, a macro's name for `Application.Run`, is a call of an object of ([`LoadedProject::object_owner`]),
/// and the macro there.
pub fn called_project(name: &str) -> Option<(u64, &str)> {
    // Only the project that made a form can load or unload it.
    if [crate::calcforms::LOAD_FORM, crate::calcforms::UNLOAD_FORM].contains(&name) {
        return Some((crate::run_values::first_owner()?, name));
    }
    let (owner, request) = name.strip_prefix(MARK)?.split_once('!')?;
    Some((owner.parse().ok()?, request))
}

impl LoadedProject {
    /// Other projects may get this one's objects, and this one theirs. `model` is the object model that its macros see.
    pub fn share_objects(&self, model: &Rc<dyn ObjectModel>) {
        PROJECTS.with_borrow_mut(|projects| {
            projects.retain(|(session, _)| session.strong_count() > 0);
            projects.push((self.session.form_session(), Rc::downgrade(model)));
        });
    }

    /// Who the objects that this project makes belong to. It changes when `End` clears the project's variables.
    pub fn object_owner(&self) -> u64 {
        self.session.form_session().upgrade().map_or(0, |session| session.object_owner())
    }
}

/// `Application.Run` hands a value from one project to another.
pub(crate) fn expect_objects() {
    calcvba_runtime::stand_in::set_stand_ins(Some(stand_in));
}

/// The object model of the project whose code runs now, once projects have handed objects to each other.
pub(crate) fn running_model() -> Option<Rc<dyn ObjectModel>> {
    if !calcvba_runtime::stand_in::has_stand_ins() {
        return None;
    }
    let running = calcvba_runtime::object_owner::RuntimeObjectOwner::current_id();
    PROJECTS.with_borrow(|projects| {
        projects.iter().find(|(session, _)| session.upgrade().is_some_and(|session| session.object_owner() == running))?.1.upgrade()
    })
}

fn stand_in(object: &ObjectRef) -> Option<ObjectRef> {
    let services = Rc::new(StandIn::of(object, running_model()?));
    let identity = Rc::as_ptr(&services).cast();
    // SAFETY: the object keeps the services, whose address is the identity, for as long as it lives, and the views that it
    // gives are of the document behind the object, which keeps itself.
    let own = unsafe { HostObject::new_with_services(api::object::IDISPATCH, vec![], services.clone(), identity, services) };
    Some(own.object_ref())
}

/// The value of an object of a project that code gives to a member without `Set`: `Range("A1") = OLEObjects(1).Object`.
/// `None` for one without a default member.
pub(crate) fn default_value(object: &ObjectRef, model: &Rc<dyn ObjectModel>) -> Result<Option<Variant>, api::TypedFault> {
    use calcvba_runtime::RuntimeMemberInvokeKind as K;
    let class = object.class_descriptor().dispatch_interface();
    if !class.is_some_and(|class| class.members.iter().any(|own| own.is_default_member && matches!(own.invoke_kind, K::Method | K::PropertyGet))) {
        return Ok(None);
    }
    let mut context = api::TypedContext { remaining_blocks: 0 };
    StandIn::of(object, model.clone()).call(None, DynamicMemberKind::Get, &mut [], &mut context).map(Some)
}

struct StandIn {
    object: ObjectRef,
    /// The sheet or workbook that `object`, a module such as `Sheet1`, stands for.
    document: Option<HostObject>,
    application: HostObject,
}

/// A call of what `module`, a sheet's or workbook's own module in the workbook `book`, has under `name`. `None`: it has nothing.
pub(crate) fn module_member(
    model: &Rc<dyn ObjectModel>, book: &str, module: &str, name: &str, call: &DynamicMemberCall, arguments: &mut [Variant],
    context: &mut api::TypedContext,
) -> Option<Result<Variant, api::TypedFault>> {
    // The property of a sheet's module for a control on it asks the sheet itself, which may have lost the control.
    let asked = arguments.is_empty().then(|| format!("{book}!{module}.{name}"));
    if asked.is_some() && ASKED.with_borrow(|before| before.contains(&asked)) {
        return None;
    }
    ASKED.with_borrow_mut(|before| before.push(asked));
    let answer = module_call(model, book, module, name, call, arguments, context);
    ASKED.with_borrow_mut(Vec::pop);
    answer
}

fn module_call(
    model: &Rc<dyn ObjectModel>, book: &str, module: &str, name: &str, call: &DynamicMemberCall, arguments: &mut [Variant],
    context: &mut api::TypedContext,
) -> Option<Result<Variant, api::TypedFault>> {
    let application = crate::projection::wrap_object(model.clone(), model.application(), None);
    let document = format!("'{}'!{MODULE}.CalcVbaDocument", book.replace('\'', "''"));
    let document = run(&application, document, vec![Variant::from_string(module)], context).ok()?;
    let own = StandIn::of(&document.as_object_ref()?, model.clone());
    if !own.has(name, call.kind) {
        return None;
    }
    if call.arguments.iter().any(|argument| argument.name.is_some()) {
        return Some(Err(crate::projection::fault(446, "Object doesn't support named arguments")));
    }
    Some(own.call(Some(name), call.kind, arguments, context))
}

/// `Application.Run` of `name`.
fn run(application: &HostObject, name: String, arguments: Vec<Variant>, context: &mut api::TypedContext) -> Result<Variant, api::TypedFault> {
    let mut values = vec![Variant::from_string(name)];
    values.extend(arguments);
    let call = DynamicMemberCall {
        name: Some("Run".to_owned()),
        kind: DynamicMemberKind::Method,
        arguments: (0..values.len()).map(|alias| DynamicArgument { name: None, by_ref: false, alias }).collect(),
    };
    application.invoke_dynamic(&call, &mut values, context)
}

impl StandIn {
    /// Answers for `object` in the project whose object model is `model`.
    fn of(object: &ObjectRef, model: Rc<dyn ObjectModel>) -> Self {
        let application = model.application();
        Self {
            object: object.clone(),
            document: calcvba_hal::host_objects::host_object(object),
            application: crate::projection::wrap_object(model, application, None),
        }
    }

    fn run(&self, helper: &str, arguments: Vec<Variant>, context: &mut api::TypedContext) -> Result<Variant, api::TypedFault> {
        let name = format!("{MARK}{}!{MODULE}.{helper}", self.object.object_owner_id().unwrap_or_default());
        let mut values = vec![Variant::from_object_ref(self.object.clone())];
        values.extend(arguments);
        run(&self.application, name, values, context)
    }

    /// The document that answers `name`, which its module does not have.
    fn document_with(&self, name: Option<&str>, kind: DynamicMemberKind) -> Option<&HostObject> {
        self.document.as_ref().filter(|_| !name.is_some_and(|name| self.has(name, kind)))
    }

    /// Whether the class of the object has a public member `name` that a call of `kind` reaches.
    fn has(&self, name: &str, kind: DynamicMemberKind) -> bool {
        use calcvba_runtime::RuntimeMemberInvokeKind as K;
        let fits = |own: K| match kind {
            DynamicMemberKind::Method | DynamicMemberKind::Get => matches!(own, K::Method | K::PropertyGet),
            DynamicMemberKind::Let => own == K::PropertyLet,
            DynamicMemberKind::Set => own == K::PropertySet,
        };
        let class = self.object.class_descriptor().dispatch_interface();
        class.is_some_and(|class| {
            class.members.iter().any(|member| member.externally_visible && fits(member.invoke_kind) && member.name.eq_ignore_ascii_case(name))
        })
    }

    fn call(
        &self, name: Option<&str>, kind: DynamicMemberKind, arguments: &mut [Variant], context: &mut api::TypedContext,
    ) -> Result<Variant, api::TypedFault> {
        let number = match kind {
            DynamicMemberKind::Method => 1,
            DynamicMemberKind::Get => 2,
            DynamicMemberKind::Let => 4,
            DynamicMemberKind::Set => 8,
        };
        let given = arguments.iter().rposition(|value| !crate::run_values::is_missing(value)).map_or(0, |last| last + 1);
        let given = Variant::from_safearray(SafeArray::from_variants(arguments[..given].to_vec()));
        let answer = self.run("CalcVbaCall", vec![Variant::from_string(name.unwrap_or_default()), Variant::from_i32(number), given], context)?;
        let mut parts = elements(&answer).into_iter();
        let value = parts.next().unwrap_or_else(Variant::empty);
        // What the procedure did to its ByRef arguments.
        for (argument, now) in arguments.iter_mut().zip(parts.next().iter().flat_map(elements)) {
            *argument = now;
        }
        Ok(value)
    }
}

fn elements(array: &Variant) -> Vec<Variant> {
    array.as_safearray().and_then(|array| array.enumeration_elements()).unwrap_or_default()
}

impl HostObjectServices for StandIn {
    fn type_name(&self) -> Option<String> {
        Some(self.object.class_descriptor().type_name().to_string())
    }

    fn default_value(&self, context: &mut api::TypedContext) -> Option<Result<Variant, api::TypedFault>> {
        Some(self.call(None, DynamicMemberKind::Get, &mut [], context))
    }

    fn invoke_dynamic(
        &self, call: &DynamicMemberCall, arguments: &mut [Variant], context: &mut api::TypedContext,
    ) -> Result<Variant, api::TypedFault> {
        if let Some(document) = self.document_with(call.name.as_deref(), call.kind) {
            return document.invoke_dynamic(call, arguments, context);
        }
        if call.arguments.iter().any(|argument| argument.name.is_some()) {
            return Err(crate::projection::fault(446, "Object doesn't support named arguments"));
        }
        self.call(call.name.as_deref(), call.kind, arguments, context)
    }

    fn invoke_early(
        &self, call: &EarlyMemberCall<'_>, arguments: &mut [Variant], context: &mut api::TypedContext,
    ) -> Result<Variant, api::TypedFault> {
        match self.document_with(Some(call.name), call.kind) {
            Some(document) => document.invoke_early(call, arguments, context),
            None => self.call(Some(call.name), call.kind, arguments, context),
        }
    }

    fn resolve_interface(&self, iid: InterfaceId) -> Result<HostObject, i32> {
        self.document.as_ref().ok_or(13)?.resolve_interface(iid)
    }

    fn subscribe_event(&self, event: &EventDescriptor, callback: EventCallback) -> Result<EventSubscription, i32> {
        self.document.as_ref().ok_or(438)?.subscribe_event(event, callback)
    }

    fn enumerator(&self, context: &mut api::TypedContext) -> Result<HostEnumerator, i32> {
        let items = self.run("CalcVbaItems", vec![], context).map_err(|fault| fault.publish(context))?;
        let items = items.as_object_ref().and_then(|items| items.native_collection_snapshot()).unwrap_or_default();
        let mut items = items.into_iter().map(api::Value::Variant);
        Ok(HostEnumerator::new(move |_| Ok(items.next())))
    }
}
