use crate::XllSignature;
use calc_fml::{CallableDescriptor, CallableParameter};
use calc_value::{CalcValue, CoreRef};

/// The documentation `xlfRegister` carries beyond the call: the optional arguments from the
/// fifth on. Each is empty (or absent) when the add-in left it out.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RegistrationDocs {
    /// The comma-separated argument names (`argument_text`), split and trimmed.
    pub argument_names: Vec<String>,
    /// The function category (`category`): a name or a number as Excel's category list has it.
    pub category: String,
    /// The shortcut key of a command (`shortcut_text`).
    pub shortcut: String,
    /// The help topic (`help_topic`): `file!topic` for a help file.
    pub help_topic: String,
    /// The description of the function (`function_help`).
    pub function_help: String,
    /// One description per argument (`argument_help1` onwards).
    pub argument_help: Vec<String>,
}

impl RegistrationDocs {
    /// What a person sees of the function: its name, argument names and help, with where it came from. An
    /// argument the add-in did not name is `arg1`, `arg2`...
    pub fn descriptor(&self, name: &str, origin: String, signature: &XllSignature) -> CallableDescriptor {
        let count = signature.arguments.len().saturating_sub(usize::from(signature.asynchronous));
        let parameters = (0..count)
            .map(|index| {
                let name = self.argument_names.get(index).filter(|name| !name.is_empty());
                CallableParameter::named(
                    name.unwrap_or(&format!("arg{}", index + 1)),
                    self.argument_help.get(index).map(String::as_str).unwrap_or_default(),
                )
            })
            .collect();
        CallableDescriptor {
            name: name.into(),
            origin,
            category: self.category.clone(),
            description: self.function_help.clone(),
            help_topic: crate::function_info::help_topic(&self.help_topic),
            parameters: CallableParameter::with_dots(parameters),
            volatile: signature.volatile,
            thread_safe: signature.thread_safe,
            asynchronous: signature.asynchronous,
            hidden: false,
        }
    }
}

/// The text of an optional `xlfRegister` argument: empty when the add-in left it out, passed
/// something that is not text, or gave a number (a category may be one; it is kept as written).
fn optional_text(value: Option<&CalcValue>) -> String {
    match value.map(CalcValue::core_ref) {
        Some(CoreRef::Text(t)) => String::from_utf16_lossy(t.utf16_code_units()),
        Some(CoreRef::Number(n)) => n.to_string(),
        _ => String::new(),
    }
}

/// The documentation arguments of `xlfRegister`: argument names (5th), category (7th), shortcut
/// (8th), help topic (9th), function help (10th) and one help text per argument (11th on).
pub fn registration_docs(values: &[CalcValue]) -> RegistrationDocs {
    let names = optional_text(values.get(4));
    RegistrationDocs {
        argument_names: if names.trim().is_empty() {
            Vec::new()
        } else {
            names.split(',').map(|n| n.trim().to_owned()).collect()
        },
        category: optional_text(values.get(6)),
        shortcut: optional_text(values.get(7)),
        help_topic: optional_text(values.get(8)),
        function_help: optional_text(values.get(9)),
        argument_help: argument_help(values.get(10..).unwrap_or_default()),
    }
}

/// Excel's Function Wizard cuts the end off the last argument's text, so PyXLL writes `.#` after it for Excel to cut.
fn argument_help(values: &[CalcValue]) -> Vec<String> {
    let mut texts: Vec<String> = values.iter().map(|value| optional_text(Some(value))).collect();
    if let Some(last) = texts.last_mut() && last.ends_with(".#") {
        last.pop();
    }
    texts
}
