//! OneCalc's application and Book1 shell. Workbook operations require DNA Calc (dc-svqh).

use super::ApplicationHost;
use crate::geometry::{bad_count, boolean, type_mismatch};
use crate::policy::{HostKind, HostProfile, PolicyChecker};
use crate::{
    AutoError, AutoValue, Call, Descriptor, Handlers, InvokeKind, ObjectKey, ObjectModel, ObjectRef,
};

/// Application object model profile for calls that do not require a workbook session.
pub struct ValuesOnly<H: ApplicationHost> {
    host: H,
    policy: PolicyChecker,
    handlers: Handlers<Self>,
}

/// Construct an identity from a descriptor name; profiles do not carry interface numbers.
pub fn object(interface: &str, key: ObjectKey) -> ObjectRef {
    let d = Descriptor::get();
    ObjectRef::new(
        d.default_interface(d.id(interface).expect("profile interface in descriptor")),
        key,
    )
}

impl<H: ApplicationHost> ValuesOnly<H> {
    /// Register the values-only member handlers and attach their application services.
    pub fn new(host: H) -> Self {
        Self::with_policy(host, PolicyChecker::default())
    }

    /// Attach application services and the execution policy used to check member calls.
    pub fn with_policy(host: H, policy: PolicyChecker) -> Self {
        let mut handlers = Handlers::new();
        handlers.on(
            "Application",
            "Application",
            InvokeKind::Get,
            Self::application_member,
        );
        handlers.on("Application", "Parent", InvokeKind::Get, Self::parent);
        handlers.on(
            "Workbooks",
            "Application",
            InvokeKind::Get,
            Self::application_member,
        );
        handlers.on("Workbooks", "Parent", InvokeKind::Get, Self::parent);
        handlers.on(
            "Workbook",
            "Application",
            InvokeKind::Get,
            Self::application_member,
        );
        handlers.on("Workbook", "Parent", InvokeKind::Get, Self::parent);
        handlers.on(
            "Worksheet",
            "Application",
            InvokeKind::Get,
            Self::application_member,
        );
        handlers.on("Worksheet", "Parent", InvokeKind::Get, Self::parent);
        handlers.on(
            "Window",
            "Application",
            InvokeKind::Get,
            Self::application_member,
        );
        handlers.on("Window", "Parent", InvokeKind::Get, Self::parent);
        handlers.on(
            "Application",
            "Name",
            InvokeKind::Get,
            Self::application_name,
        );
        handlers.on("Application", "Version", InvokeKind::Get, Self::version);
        handlers.on("Application", "Hwnd", InvokeKind::Get, Self::hwnd);
        handlers.on("Application", "Hinstance", InvokeKind::Get, |m, _, call| {
            Self::no_args(call)?;
            Ok(AutoValue::I4(m.host.hinstance() as i32))
        });
        // A number that a LongPtr takes. The model has no whole numbers of 64 bits.
        handlers.on("Application", "HinstancePtr", InvokeKind::Get, |m, _, call| {
            Self::no_args(call)?;
            Ok(AutoValue::R8(m.host.hinstance() as f64))
        });
        handlers.on("Application", "EnableEvents", InvokeKind::Get, Self::events);
        handlers.on(
            "Application",
            "AutomationSecurity",
            InvokeKind::Get,
            Self::security,
        );
        handlers.on(
            "Application",
            "Path",
            InvokeKind::Get,
            Self::application_path,
        );
        handlers.on("Application", "Workbooks", InvokeKind::Get, Self::workbooks);
        handlers.on(
            "Application",
            "ActiveWorkbook",
            InvokeKind::Get,
            Self::active_workbook,
        );
        handlers.on(
            "Application",
            "ActiveSheet",
            InvokeKind::Get,
            Self::active_sheet,
        );
        handlers.on(
            "Application",
            "Caller",
            InvokeKind::Get,
            Self::needs_workbook,
        );
        handlers.on(
            "Application",
            "ThisCell",
            InvokeKind::Get,
            Self::needs_workbook,
        );
        handlers.on(
            "Application",
            "Range",
            InvokeKind::Get,
            Self::needs_workbook,
        );
        handlers.on(
            "Application",
            "WorksheetFunction",
            InvokeKind::Get,
            Self::functions,
        );
        handlers.on("Workbooks", "Count", InvokeKind::Get, Self::count);
        handlers.on("Workbooks", "Item", InvokeKind::Get, Self::item);
        handlers.on("Workbooks", "_Default", InvokeKind::Get, Self::item);
        handlers.on("Workbook", "Name", InvokeKind::Get, Self::book_name);
        handlers.on("Workbook", "FullName", InvokeKind::Get, Self::book_name);
        handlers.on("Workbook", "Path", InvokeKind::Get, Self::book_path);
        handlers.on(
            "Workbook",
            "ActiveSheet",
            InvokeKind::Get,
            Self::active_sheet,
        );
        handlers.on("Worksheet", "Name", InvokeKind::Get, Self::sheet_name);
        handlers.on("Window", "Hwnd", InvokeKind::Get, Self::hwnd);
        // No geometry-only Range objects exist without a workbook. Keep the described
        // refusal surface so every values-only Range request has the same workbook error.
        for member in [
            "Address",
            "Row",
            "Column",
            "Count",
            "Worksheet",
            "Application",
            "Parent",
            "Value",
            "Value2",
        ] {
            handlers.on("Range", member, InvokeKind::Get, Self::needs_workbook);
        }
        handlers.on("Application", "Run", InvokeKind::Method, Self::run);
        handlers.on("Application", "Quit", InvokeKind::Method, Self::quit);
        handlers.on("Application", "Visible", InvokeKind::Get, Self::get_visible);
        handlers.on("Application", "Visible", InvokeKind::Put, Self::put_visible);
        handlers.on("Application", "UserControl", InvokeKind::Get, Self::get_user_control);
        handlers.on("Application", "UserControl", InvokeKind::Put, Self::put_user_control);
        handlers.on(
            "Application",
            "Union",
            InvokeKind::Method,
            Self::needs_workbook,
        );
        handlers.on(
            "Application",
            "EnableEvents",
            InvokeKind::Put,
            Self::put_events,
        );
        super::worksheet_function::register(
            &mut handlers,
            Self::worksheet_function,
            Self::application_member,
            Self::creator,
        );
        let local = HostProfile::new(HostKind::local());
        let policy = policy.with_default_provisions(move |need| local.provision(need));
        Self {
            host,
            handlers,
            policy,
        }
    }
    /// Borrow the attached application services.
    pub fn host(&self) -> &H {
        &self.host
    }
    /// Borrow the execution policy and host provision checker.
    pub fn policy(&self) -> &PolicyChecker {
        &self.policy
    }
    /// Borrow the handler table for inspection or composition with another profile.
    pub fn handlers(&self) -> &Handlers<Self> {
        &self.handlers
    }
    fn worksheet_function(&self, _: &ObjectRef, call: &Call<'_>) -> Result<AutoValue, AutoError> {
        super::worksheet_function::dispatch(
            call,
            super::worksheet_function::to_calc,
            |name, args| {
                super::worksheet_function::catalogue_call(
                    name,
                    args,
                    &mut calc_func::EvalServices::new(&calc_value::NumericMode::default()),
                )
            },
        )
    }
    fn needs_workbook(_: &Self, _: &ObjectRef, _: &Call<'_>) -> Result<AutoValue, AutoError> {
        Err(AutoError::excel(1004, "needs a workbook: open in DNA Calc"))
    }
    fn no_args(call: &Call<'_>) -> Result<(), AutoError> {
        if call.args.is_empty() {
            Ok(())
        } else {
            Err(bad_count())
        }
    }
    /// Dispatch an Application member with access to the configured values-only services.
    pub fn application_member(
        &self,
        _: &ObjectRef,
        call: &Call<'_>,
    ) -> Result<AutoValue, AutoError> {
        Self::no_args(call)?;
        Ok(AutoValue::Object(self.application()))
    }
    fn parent(&self, target: &ObjectRef, call: &Call<'_>) -> Result<AutoValue, AutoError> {
        Self::no_args(call)?;
        Ok(AutoValue::Object(match target.key {
            ObjectKey::Worksheet { workbook, .. } => {
                object("Workbook", ObjectKey::Workbook(workbook))
            }
            ObjectKey::Window => object("Workbook", ObjectKey::Workbook(0)),
            _ => self.application(),
        }))
    }
    /// Shared Workbooks.Item parsing; the workbook profile supplies its current name and identity.
    pub fn workbook_item(
        call: &Call<'_>,
        name: &str,
        workbook: u64,
    ) -> Result<AutoValue, AutoError> {
        if call.args.len() != 1 {
            return Err(bad_count());
        }
        let found = match call.arg(0) {
            AutoValue::Text(text) => text.to_string_lossy().eq_ignore_ascii_case(name),
            AutoValue::I2(n) => *n == 1,
            AutoValue::I4(n) => *n == 1,
            AutoValue::R8(n) => *n == 1.,
            AutoValue::R4(n) => *n == 1.,
            _ => false,
        };
        if found {
            Ok(AutoValue::Object(object(
                "Workbook",
                ObjectKey::Workbook(workbook),
            )))
        } else {
            Err(AutoError::Status(0x8002_000Bu32 as i32))
        }
    }
    fn item(&self, _: &ObjectRef, call: &Call<'_>) -> Result<AutoValue, AutoError> {
        Self::workbook_item(call, "Book1", 0)
    }
    fn application_name(&self, _: &ObjectRef, call: &Call<'_>) -> Result<AutoValue, AutoError> {
        Self::no_args(call)?;
        Ok(AutoValue::text("Microsoft Excel"))
    }
    fn version(&self, _: &ObjectRef, call: &Call<'_>) -> Result<AutoValue, AutoError> {
        Self::no_args(call)?;
        Ok(AutoValue::text("16.0"))
    }
    fn hwnd(&self, _: &ObjectRef, call: &Call<'_>) -> Result<AutoValue, AutoError> {
        Self::no_args(call)?;
        Ok(AutoValue::I4(self.host.hwnd() as i32))
    }
    fn events(&self, _: &ObjectRef, call: &Call<'_>) -> Result<AutoValue, AutoError> {
        Self::no_args(call)?;
        Ok(AutoValue::Bool(self.host.events_enabled()))
    }
    fn security(&self, _: &ObjectRef, call: &Call<'_>) -> Result<AutoValue, AutoError> {
        Self::no_args(call)?;
        Ok(AutoValue::I4(1))
    }
    fn application_path(&self, _: &ObjectRef, call: &Call<'_>) -> Result<AutoValue, AutoError> {
        Self::no_args(call)?;
        Ok(AutoValue::text(&self.host.path()?))
    }
    fn workbooks(&self, _: &ObjectRef, call: &Call<'_>) -> Result<AutoValue, AutoError> {
        Self::no_args(call)?;
        Ok(AutoValue::Object(object("Workbooks", ObjectKey::Workbooks)))
    }
    fn active_workbook(&self, _: &ObjectRef, call: &Call<'_>) -> Result<AutoValue, AutoError> {
        Self::no_args(call)?;
        Ok(AutoValue::Object(object(
            "Workbook",
            ObjectKey::Workbook(0),
        )))
    }
    fn book_name(&self, _: &ObjectRef, call: &Call<'_>) -> Result<AutoValue, AutoError> {
        Self::no_args(call)?;
        Ok(AutoValue::text("Book1"))
    }
    fn book_path(&self, _: &ObjectRef, call: &Call<'_>) -> Result<AutoValue, AutoError> {
        Self::no_args(call)?;
        Ok(AutoValue::text(""))
    }
    fn sheet_name(&self, _: &ObjectRef, call: &Call<'_>) -> Result<AutoValue, AutoError> {
        Self::no_args(call)?;
        Ok(AutoValue::text(
            &self.host.shell_sheet().unwrap_or_default(),
        ))
    }
    fn functions(&self, _: &ObjectRef, call: &Call<'_>) -> Result<AutoValue, AutoError> {
        Self::no_args(call)?;
        Ok(AutoValue::Object(object(
            "WorksheetFunction",
            ObjectKey::WorksheetFunction,
        )))
    }
    fn creator(&self, _: &ObjectRef, call: &Call<'_>) -> Result<AutoValue, AutoError> {
        Self::no_args(call)?;
        Ok(AutoValue::I4(0x5843_454C))
    }
    fn count(&self, _: &ObjectRef, call: &Call<'_>) -> Result<AutoValue, AutoError> {
        Self::no_args(call)?;
        Ok(AutoValue::I4(1))
    }
    fn active_sheet(&self, _: &ObjectRef, call: &Call<'_>) -> Result<AutoValue, AutoError> {
        Self::no_args(call)?;
        match self.host.shell_sheet() {
            Some(_) => Ok(AutoValue::Object(object(
                "Worksheet",
                ObjectKey::Worksheet {
                    workbook: 0,
                    sheet: calc_value::SheetId::from_parts(0, 0),
                },
            ))),
            None => Err(AutoError::not_modelled(call.label(), "dc-0f1k")),
        }
    }
    fn put_events(&self, _: &ObjectRef, call: &Call<'_>) -> Result<AutoValue, AutoError> {
        if call.args.len() != 1 {
            return Err(bad_count());
        }
        self.host.set_events_enabled(boolean(call.arg(0))?);
        Ok(AutoValue::Empty)
    }
    fn quit(&self, _: &ObjectRef, call: &Call<'_>) -> Result<AutoValue, AutoError> {
        Self::no_args(call)?;
        self.host.quit()?;
        Ok(AutoValue::Empty)
    }
    fn get_visible(&self, _: &ObjectRef, call: &Call<'_>) -> Result<AutoValue, AutoError> {
        Self::no_args(call)?;
        Ok(AutoValue::Bool(self.host.visible()?))
    }
    fn put_visible(&self, _: &ObjectRef, call: &Call<'_>) -> Result<AutoValue, AutoError> {
        if call.args.len() != 1 {
            return Err(bad_count());
        }
        self.host.set_visible(boolean(call.arg(0))?)?;
        Ok(AutoValue::Empty)
    }
    fn get_user_control(&self, _: &ObjectRef, call: &Call<'_>) -> Result<AutoValue, AutoError> {
        Self::no_args(call)?;
        Ok(AutoValue::Bool(self.host.user_control()?))
    }
    fn put_user_control(&self, _: &ObjectRef, call: &Call<'_>) -> Result<AutoValue, AutoError> {
        if call.args.len() != 1 {
            return Err(bad_count());
        }
        self.host.set_user_control(boolean(call.arg(0))?)?;
        Ok(AutoValue::Empty)
    }
    fn run(&self, _: &ObjectRef, call: &Call<'_>) -> Result<AutoValue, AutoError> {
        if call.args.is_empty() || call.args.len() > 31 {
            return Err(bad_count());
        }
        let name = call.arg(0).as_text().ok_or_else(type_mismatch)?;
        // Empty and Null are values that a macro can want.
        let end = call.args.iter().rposition(|value| !value.is_missing()).map_or(1, |last| last + 1);
        self.host.run(&name, &call.args[1..end])
    }
}
impl<H: ApplicationHost> ObjectModel for ValuesOnly<H> {
    fn application(&self) -> ObjectRef {
        object("Application", ObjectKey::Application)
    }
    fn invoke(&self, target: &ObjectRef, call: &Call<'_>) -> Result<AutoValue, AutoError> {
        self.policy.check(call)?;
        self.handlers.dispatch(self, target, call, "dc-oxh8w")
    }
    fn record_refusal(&self, error: &AutoError) {
        self.host.record_refusal(error);
    }
}
