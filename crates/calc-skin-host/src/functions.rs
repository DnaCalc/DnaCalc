//! The functions that a formula can call beside the built-in ones, with the descriptions that a person is shown.

use calc_host::{CallableDescriptor, CallableDocs};
use calc_skin::{FunctionArgument, FunctionFacts, FunctionList, FunctionSource};

use crate::State;

/// Reads the `.intellisense.xml` file beside the workbook at a path, in a program that can read files.
pub type FunctionInfoReader = fn(&str) -> Option<Vec<u8>>;

/// What the file beside a workbook said, kept while the workbook has that path.
#[derive(Default)]
pub(crate) struct Beside {
    path: String,
    docs: Vec<CallableDocs>,
}

pub(crate) fn list(state: &State) -> FunctionList {
    let session = state.session();
    let host = session.host();
    let path = session.file_location().unwrap_or_default().to_owned();
    let mut beside = state.function_info.borrow_mut();
    if beside.path != path {
        let docs = state.function_info_reader
            .and_then(|read| read(&path))
            .and_then(|bytes| calc_host::function_info(&bytes).ok())
            .unwrap_or_default();
        *beside = Beside { path, docs };
    }
    FunctionList { functions: host.callable_functions(&beside.docs).into_iter().filter(|function| !function.hidden).map(facts).collect() }
}

fn facts(function: CallableDescriptor) -> FunctionFacts {
    let (source, origin) = if function.origin == "LAMBDA" {
        (FunctionSource::Name, String::new())
    } else if let Some(module) = function.origin.strip_prefix("VBA module ") {
        (FunctionSource::Vba, module.to_owned())
    } else if let Some((addin, _)) = function.origin.strip_prefix("VBA add-in ").and_then(|origin| origin.rsplit_once(", ")) {
        (FunctionSource::Addin, addin.to_owned())
    } else {
        // An XLL is known by its whole path; a person knows it by its name.
        let origin = function.origin.strip_prefix("xll ").unwrap_or(&function.origin);
        (FunctionSource::Addin, origin.rsplit(['/', '\\']).next().unwrap_or(origin).to_owned())
    };
    FunctionFacts {
        name: function.name,
        source,
        origin,
        category: category(&function.category),
        description: function.description,
        help_topic: function.help_topic,
        arguments: function.parameters.into_iter()
            .map(|held| FunctionArgument { name: held.name, description: held.description, optional: held.optional, repeats: held.repeats })
            .collect(),
    }
}

/// A category as Insert Function names it. A provider writes the number of one of Excel's (the documentation of
/// `Application.MacroOptions` numbers them), or a name of its own.
fn category(given: &str) -> String {
    const NAMES: [&str; 14] = [
        "Financial", "Date & Time", "Math & Trig", "Statistical", "Lookup & Reference", "Database", "Text", "Logical",
        "Information", "Commands", "Customizing", "Macro Control", "DDE/External", "User Defined",
    ];
    let given = given.trim();
    match given.parse::<usize>() {
        Ok(number) => NAMES.get(number.wrapping_sub(1)).copied().unwrap_or("User Defined").to_owned(),
        Err(_) if given.is_empty() => "User Defined".to_owned(),
        Err(_) => given.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_category_number_has_the_name_that_insert_function_shows() {
        for (given, shown) in [("3", "Math & Trig"), ("14", "User Defined"), ("", "User Defined"), ("77", "User Defined"), ("My tools", "My tools")] {
            assert_eq!(category(given), shown, "{given}");
        }
        let shown = facts(CallableDescriptor { origin: r"xll C:\Add ins\Adder64.xll".into(), ..CallableDescriptor::default() });
        assert_eq!((shown.source, shown.origin.as_str()), (FunctionSource::Addin, "Adder64.xll"));
        let shown = facts(CallableDescriptor { origin: "VBA add-in Tools, new.xlam, VBA module Module1".into(), ..CallableDescriptor::default() });
        assert_eq!((shown.source, shown.origin.as_str()), (FunctionSource::Addin, "Tools, new.xlam"));
    }
}
