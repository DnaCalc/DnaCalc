use crate::{Session, trial::invalid};
use calc_skin::{
    Capability, FormulaAnswer, FunctionArgument, FormulaOperation, ProviderCatalog, ProviderFunction,
    ProviderOperation, Refusal,
};

pub fn providers(session: &Session) -> ProviderCatalog {
    let descriptors = session.user_function_descriptors();
    let functions = session
        .user_function_names()
        .into_iter()
        .map(|name| {
            match descriptors
                .iter()
                .find(|item| item.name.eq_ignore_ascii_case(&name))
            {
                Some(item) => ProviderFunction {
                    name,
                    origin: item.origin.clone(),
                    signature: item.signature(),
                    description: item.description.clone(),
                    help_topic: item.help_topic.clone(),
                    arguments: item.parameters.iter()
                        .map(|held| FunctionArgument {
                            name: held.name.clone(),
                            description: held.description.clone(),
                            optional: held.optional,
                            repeats: held.repeats,
                        })
                        .collect(),
                    provenance: None,
                },
                None => ProviderFunction {
                    signature: name.clone(),
                    name,
                    origin: String::new(),
                    description: String::new(),
                    help_topic: String::new(),
                    arguments: Vec::new(),
                    provenance: None,
                },
            }
        })
        .collect();
    ProviderCatalog {
        functions,
        vba_loaded: session.has_vba_module(),
        ..Default::default()
    }
}

pub fn operate(
    session: &mut Session,
    operation: FormulaOperation,
) -> Result<FormulaAnswer, Refusal> {
    match operation {
        FormulaOperation::Provider(ProviderOperation::LoadVba { name, source }) => {
            session
                .load_vba_module(&name, &source, calc_vba::DEFAULT_STEP_BUDGET)
                .map_err(invalid)?;
        }
        FormulaOperation::Provider(ProviderOperation::UnloadVba) => session.unload_vba_module(),
        FormulaOperation::Provider(_) => {
            return Err(Refusal::NotAvailableHere {
                capability: Capability::NativeAddins,
                route: Some(calc_skin::site::SitePage::Download.url()),
            });
        }
        FormulaOperation::NativeWorkbook(calc_skin::NativeWorkbookOperation::Recent) => {
            return Ok(FormulaAnswer::NativeWorkbook(calc_skin::NativeWorkbookAnswer::Recent(None)));
        }
        FormulaOperation::NativeWorkbook(_) => {
            return Err(Refusal::NotAvailableHere {
                capability: Capability::NativeFileDialogs,
                route: Some(calc_skin::site::SitePage::Download.url()),
            });
        }
    }
    Ok(FormulaAnswer::Providers(providers(session)))
}

#[cfg(test)]
mod site_route_tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_native_add_in_refusal_routes_to_the_download_page_the_site_builds() {
        let mut session = Session::new("Sheet1").expect("a session");
        let refusal = operate(
            &mut session,
            FormulaOperation::Provider(ProviderOperation::ChooseNative),
        )
        .expect_err("native providers are refused here");
        assert_eq!(
            refusal,
            Refusal::NotAvailableHere {
                capability: Capability::NativeAddins,
                route: Some("https://dnacalc.com/download/".into()),
            }
        );
    }

    /// dc-svxa0: what the cabinet and the stage get where no native add-in loads. A VBA function
    /// is listed with its origin and no native registration; the stage answers that this host is
    /// not a native one, with no calls.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_vba_function_has_no_native_registration_and_the_stage_is_not_native_here() {
        let mut host = crate::FormulaHost::default();
        let answer = host
            .operate(FormulaOperation::Provider(ProviderOperation::LoadVba {
                name: "Module1".into(),
                source: "Public Function Twice(ByVal x As Double) As Double\nTwice = x * 2\nEnd Function".into(),
            }))
            .expect("the module loads");
        let FormulaAnswer::Providers(catalogue) = answer else {
            panic!("a catalogue")
        };
        assert!(!catalogue.native);
        let listed: Vec<_> = catalogue
            .functions
            .iter()
            .map(|f| (f.name.as_str(), f.signature.as_str(), f.origin.as_str(), f.provenance.is_none()))
            .collect();
        // A VBA function answers to its module-qualified name and its bare name: two words.
        assert_eq!(
            listed,
            [
                ("MODULE1.TWICE", "Module1.Twice(x)", "VBA module Module1", true),
                ("TWICE", "Twice(x)", "VBA module Module1", true),
            ]
        );
        let stage = host
            .handle(calc_skin::FormulaQuery::Stage(calc_skin::Trial {
                formula: "=Twice(3)".into(),
                ..Default::default()
            }))
            .expect("the stage answers");
        assert_eq!(stage, FormulaAnswer::Stage(calc_skin::Stage::default()));
    }
}
