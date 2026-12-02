use calc_js_host::{Boa, ExecLimits, FunctionsMetadata, JsAddin, JsEngine, QuickJs};
use calc_macro_security::MacroSecurity;

/// The JavaScript engine that runs an add-in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum JsBackend {
    /// Bounded by `ExecLimits` (heap ceiling and wall deadline). The default.
    #[default]
    QuickJs,
    /// Pure Rust. Has no heap ceiling and no wall-clock interrupt (dc-0oju0), so only Unguarded.
    Boa,
}

impl JsBackend {
    /// Refuse an engine that cannot honour the policy's limits, with the reason. Guarded runs only
    /// engines that enforce `ExecLimits`; Boa does not, so Guarded refuses it and the caller picks
    /// QuickJS (or V8, where built). Off runs nothing.
    pub fn admit(self, policy: MacroSecurity) -> Result<Self, String> {
        match (policy, self) {
            (MacroSecurity::Off, _) => Err("JavaScript add-in execution is off".into()),
            (MacroSecurity::Guarded, Self::Boa) => Err(
                "the Boa JavaScript engine has no heap limit or wall-clock interrupt and runs only \
                 under the Unguarded policy; use QuickJS or V8 under Guarded"
                    .into(),
            ),
            _ => Ok(self),
        }
    }
}

/// Load the module and metadata supplied by the owner of a native Office.js add-in, on QuickJS.
///
/// Guarded and Unguarded both use the bounded QuickJS runtime. The embedded face exposes no I/O
/// or workbook mutation bridge. Keep the returned add-in alive while its callables are published.
pub fn load_js_addin(
    policy: MacroSecurity,
    id: &str,
    namespace: &str,
    source: &str,
    metadata_json: &str,
) -> Result<JsAddin, String> {
    load_js_addin_on(policy, JsBackend::QuickJs, id, namespace, source, metadata_json)
}

/// As [`load_js_addin`], on the chosen engine. Boa is refused under Guarded before any parsing.
pub fn load_js_addin_on(
    policy: MacroSecurity,
    backend: JsBackend,
    id: &str,
    namespace: &str,
    source: &str,
    metadata_json: &str,
) -> Result<JsAddin, String> {
    let backend = backend.admit(policy)?;
    let metadata = FunctionsMetadata::parse(namespace, metadata_json).map_err(|e| e.to_string())?;
    let limits = ExecLimits::default();
    let engine: Box<dyn JsEngine> = match backend {
        JsBackend::QuickJs => Box::new(QuickJs::new(limits)),
        JsBackend::Boa => Box::new(Boa::new(limits)),
    };
    JsAddin::load(engine, id, source, &metadata).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn off_denies_loading_and_enabled_policies_publish_callables() {
        let load = |policy, source| {
            load_js_addin(
                policy,
                "test",
                "Probe",
                source,
                r#"{"functions":[{"id":"RUN","name":"RUN","parameters":[],"result":{}}]}"#,
            )
        };
        assert_eq!(
            load(
                MacroSecurity::Off,
                "throw new Error('unexpected evaluation')"
            )
            .unwrap_err(),
            "JavaScript add-in execution is off"
        );
        for policy in [MacroSecurity::Guarded, MacroSecurity::Unguarded] {
            let addin = load(policy, "CustomFunctions.associate('RUN', () => 1)").unwrap();
            assert!(addin.callables().contains_for(None, "Probe.RUN"));
        }
    }

    #[test]
    fn boa_runs_only_under_unguarded_and_guarded_refuses_it_with_a_reason() {
        const META: &str = r#"{"functions":[{"id":"RUN","name":"RUN","parameters":[],"result":{}}]}"#;
        const SRC: &str = "CustomFunctions.associate('RUN', () => 7)";
        let load = |policy, backend| load_js_addin_on(policy, backend, "t", "Probe", SRC, META);
        let refused = load(MacroSecurity::Guarded, JsBackend::Boa).unwrap_err();
        assert!(refused.contains("Boa") && refused.contains("Unguarded"), "{refused}");
        assert_eq!(
            load(MacroSecurity::Off, JsBackend::Boa).unwrap_err(),
            "JavaScript add-in execution is off"
        );
        // Guarded still runs QuickJS; Unguarded runs both, and Boa answers the same call.
        for (policy, backend) in [
            (MacroSecurity::Guarded, JsBackend::QuickJs),
            (MacroSecurity::Unguarded, JsBackend::QuickJs),
            (MacroSecurity::Unguarded, JsBackend::Boa),
        ] {
            let addin = load(policy, backend).unwrap();
            let table = addin.callables().clone();
            let result = table.resolve(table.bind(None, "Probe.RUN").unwrap()).unwrap().call(&[]);
            assert_eq!(result, Ok(calc_value::CalcValue::number(7.)), "{policy:?} {backend:?}");
        }
    }
}
