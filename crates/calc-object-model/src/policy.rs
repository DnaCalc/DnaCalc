//! Capability reach for Automation members. The caller's host supplies its level and audit sink.

use crate::{
    AutoError, Call,
    descriptor::{Capability, Need},
};
use std::collections::BTreeMap;
use std::rc::Rc;

pub use calc_macro_security::MacroSecurity;

/// How a host supplies a facility, ordered from absent to native.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Provision {
    /// The host cannot supply the facility.
    Reject,
    /// Access requires platform or user permission.
    Mediated,
    /// A portable implementation supplies the facility.
    Replace,
    /// An adapter emulates the Excel facility.
    Shim,
    /// The host supplies a value or UI response.
    Host,
    /// The workbook model supplies the facility.
    Model,
    /// The host supplies the facility directly.
    Native,
}

/// Execution environment. A browser client can use a remote engine or a local worker.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HostKind {
    /// Windows desktop.
    Windows,
    /// macOS desktop.
    Macos,
    /// Linux desktop.
    Linux,
    /// Headless CLI or service.
    Server,
    /// Native engine with a remote browser front end.
    WebHosted,
    /// Engine running inside a browser worker.
    WebWasm,
    /// Engine running under a WASI runtime.
    Wasi,
}

impl HostKind {
    /// All report columns in the order used by the provision table.
    pub const ALL: [Self; 7] = [
        Self::Windows,
        Self::Macos,
        Self::Linux,
        Self::Server,
        Self::WebHosted,
        Self::WebWasm,
        Self::Wasi,
    ];

    /// Name used in reports and on the command line.
    pub const fn key(self) -> &'static str {
        match self {
            Self::Windows => "windows",
            Self::Macos => "macos",
            Self::Linux => "linux",
            Self::Server => "server",
            Self::WebHosted => "web-hosted",
            Self::WebWasm => "web-wasm",
            Self::Wasi => "wasi",
        }
    }

    /// Default for the local build. A headless or remote embedder supplies its own profile.
    pub const fn local() -> Self {
        if cfg!(target_os = "wasi") {
            Self::Wasi
        } else if cfg!(target_arch = "wasm32") {
            Self::WebWasm
        } else if cfg!(windows) {
            Self::Windows
        } else if cfg!(target_os = "macos") {
            Self::Macos
        } else if cfg!(target_os = "linux") {
            Self::Linux
        } else {
            Self::Server
        }
    }

    const fn provision(self, need: Need) -> Provision {
        use Provision::{Host, Mediated, Model, Native, Reject, Replace, Shim};
        // Column order follows PORTABLE_EXECUTION.md section 2.2 and HostKind::ALL.
        let row = match need {
            Need::FileTree => [Native, Native, Native, Native, Native, Shim, Native],
            Need::PersonalDisk => [Native, Native, Native, Native, Mediated, Mediated, Native],
            Need::WindowsPath | Need::FileAttributes | Need::Environment | Need::Settings => {
                [Native, Shim, Shim, Shim, Shim, Shim, Shim]
            }
            Need::Process | Need::Xll | Need::OsCom | Need::Dde | Need::Mail => {
                [Native, Reject, Reject, Reject, Reject, Reject, Reject]
            }
            Need::NativeLibrary => [Native, Native, Native, Native, Reject, Reject, Reject],
            Need::PortableClass => [
                Replace, Replace, Replace, Replace, Replace, Replace, Replace,
            ],
            Need::Network => [Native, Native, Native, Native, Native, Mediated, Reject],
            // DNA Calc's own window presses them; no other program gets them.
            Need::Keys => [Host, Host, Host, Reject, Host, Host, Reject],
            Need::Dialog => [Host, Host, Host, Reject, Host, Reject, Reject],
            Need::Forms => [Native, Replace, Replace, Reject, Replace, Replace, Reject],
            Need::FileDialog => [Host, Host, Host, Reject, Host, Mediated, Reject],
            Need::Clipboard => [Host, Host, Host, Model, Mediated, Mediated, Model],
            Need::Print => [Host, Host, Host, Replace, Host, Host, Reject],
            Need::OpenExternal => [Native, Native, Native, Reject, Mediated, Mediated, Reject],
            Need::Block => [Native, Native, Native, Native, Native, Reject, Native],
            Need::Codegen => [Native, Native, Native, Native, Native, Reject, Reject],
            Need::Locale | Need::Codepage | Need::InternalClipboard | Need::CommandBars => {
                [Model; 7]
            }
            Need::Clock | Need::Identity | Need::Status => [Host; 7],
            Need::EventLoop => [Host, Host, Host, Host, Host, Host, Reject],
        };
        row[self as usize]
    }
}

/// Default provisions for one host, with facilities an embedder can configure.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HostProfile {
    kind: HostKind,
    overrides: BTreeMap<Need, Provision>,
}

impl HostProfile {
    /// Windows desktop defaults.
    pub const WINDOWS: Self = Self::new(HostKind::Windows);
    /// macOS desktop defaults.
    pub const MACOS: Self = Self::new(HostKind::Macos);
    /// Linux desktop defaults.
    pub const LINUX: Self = Self::new(HostKind::Linux);
    /// Headless CLI or service defaults.
    pub const SERVER: Self = Self::new(HostKind::Server);
    /// Remote browser front-end defaults.
    pub const WEB_HOSTED: Self = Self::new(HostKind::WebHosted);
    /// Browser worker defaults.
    pub const WEB_WASM: Self = Self::new(HostKind::WebWasm);
    /// WASI runtime defaults.
    pub const WASI: Self = Self::new(HostKind::Wasi);

    /// Start with a host's default provisions.
    pub const fn new(kind: HostKind) -> Self {
        Self {
            kind,
            overrides: BTreeMap::new(),
        }
    }

    /// Environment from which the profile takes its defaults.
    pub const fn kind(&self) -> HostKind {
        self.kind
    }

    /// Effective provision for a facility.
    pub fn provision(&self, need: Need) -> Provision {
        self.overrides
            .get(&need)
            .copied()
            .unwrap_or_else(|| self.kind.provision(need))
    }

    /// Record a facility provided by this embedding or disabled in it.
    pub fn with_provision(mut self, need: Need, provision: Provision) -> Self {
        self.overrides.insert(need, provision);
        self
    }
}

/// The first facility a call needs that the host cannot supply.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unavailable {
    /// The first unavailable facility.
    pub capability: Need,
    /// An alternative host when one is known.
    pub route: Option<&'static str>,
}

/// Check availability without consulting the caller's authority.
pub fn check_availability(
    needs: &[Need],
    provision: impl Fn(Need) -> Provision,
) -> Result<(), Unavailable> {
    let Some(capability) = needs
        .iter()
        .copied()
        .find(|need| provision(*need) == Provision::Reject)
    else {
        return Ok(());
    };
    let route = match capability {
        Need::Xll | Need::OsCom | Need::Process | Need::Dde | Need::Mail => {
            Some("DNA Calc on Windows")
        }
        Need::NativeLibrary => Some("native DNA Calc"),
        Need::Keys | Need::Dialog | Need::Forms | Need::FileDialog | Need::Print => Some("DNA Calc desktop"),
        _ => None,
    };
    Err(Unavailable { capability, route })
}

/// One decision per reaching or unavailable call.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PolicyAudit {
    /// Descriptor member named as `Interface.Member`.
    pub subject: String,
    /// All capabilities declared for the member.
    pub reach: Vec<Capability>,
    /// Execution level used for this decision.
    pub level: MacroSecurity,
    /// Whether the policy allowed the call.
    pub allowed: bool,
    /// Automation error number for a denial, when present.
    pub error_number: Option<i32>,
    /// Host facility that prevented the call from reaching the policy decision.
    pub unavailable: Option<Unavailable>,
}

/// Checks an Automation call against the execution level supplied by its host.
#[derive(Clone)]
pub struct PolicyChecker {
    level: Rc<dyn Fn() -> MacroSecurity>,
    audit: Rc<dyn Fn(PolicyAudit)>,
    provision: Option<Rc<dyn Fn(Need) -> Provision>>,
}

impl Default for PolicyChecker {
    /// Existing trusted in-process callers retain their access. Hosts running restricted
    /// code supply its level and audit sink when they construct the profile.
    fn default() -> Self {
        Self::new(|| MacroSecurity::Unguarded, |_| {})
    }
}

impl PolicyChecker {
    /// Use the supplied execution-level lookup and audit callback for each call that declares
    /// outside capabilities.
    pub fn new(
        level: impl Fn() -> MacroSecurity + 'static,
        audit: impl Fn(PolicyAudit) + 'static,
    ) -> Self {
        Self {
            level: Rc::new(level),
            audit: Rc::new(audit),
            provision: None,
        }
    }

    /// Use an embedder's provisions before checking authority.
    pub fn with_provisions(mut self, provision: impl Fn(Need) -> Provision + 'static) -> Self {
        self.provision = Some(Rc::new(provision));
        self
    }

    /// Install the host's default provisions when the embedder supplied no overrides.
    pub fn with_default_provisions(
        mut self,
        provision: impl Fn(Need) -> Provision + 'static,
    ) -> Self {
        if self.provision.is_none() {
            self.provision = Some(Rc::new(provision));
        }
        self
    }

    /// The level that the calling code runs at.
    pub fn level(&self) -> MacroSecurity {
        (self.level)()
    }

    /// Check the member's required facilities before consulting execution policy.
    pub fn check(&self, call: &Call<'_>) -> Result<(), AutoError> {
        let reach = &call.member.reach;
        if let Some(provision) = &self.provision
            && let Err(unavailable) = check_availability(&call.member.needs, |need| provision(need))
        {
            let subject = call.label();
            let error = AutoError::NotAvailableHere {
                capability: unavailable.capability,
                route: unavailable.route,
                subject: subject.clone(),
            };
            (self.audit)(PolicyAudit {
                subject,
                reach: reach.clone(),
                level: (self.level)(),
                allowed: false,
                error_number: Some(error.number()),
                unavailable: Some(unavailable),
            });
            return Err(error);
        }

        if reach.is_empty() {
            return Ok(());
        }
        let subject = call.label();
        let level = (self.level)();
        let denied = reach.iter().copied().find(|capability| match level {
            MacroSecurity::Off => true,
            MacroSecurity::Guarded => !capability.allowed_in_guarded(),
            MacroSecurity::Unguarded => false,
        });
        (self.audit)(PolicyAudit {
            subject: subject.clone(),
            reach: reach.clone(),
            level,
            allowed: denied.is_none(),
            error_number: denied.map(|_| 70),
            unavailable: None,
        });
        match denied {
            None => Ok(()),
            Some(capability) => Err(AutoError::PolicyDenied {
                capability: capability.key(),
                subject,
                number: 70,
            }),
        }
    }
}
