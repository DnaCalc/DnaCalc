//! The functions that a formula can call beside the built-in ones (new in 1.88): what a person is shown while typing a call.

use serde::{Deserialize, Serialize};

/// Where a function that is not built in comes from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum FunctionSource {
    /// An add-in of the program, one in VBA too.
    #[default]
    Addin,
    /// VBA code of the workbook.
    Vba,
    /// A name of the workbook whose formula is a LAMBDA.
    Name,
}

/// An argument as the function's author described it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FunctionArgument {
    pub name: String,
    /// What it is for; empty when its author gave no text.
    #[serde(default)]
    pub description: String,
    /// A call may leave it out.
    #[serde(default)]
    pub optional: bool,
    /// It is the last one and stands for any number of arguments.
    #[serde(default)]
    pub repeats: bool,
}

/// A function that is not built in.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FunctionFacts {
    pub name: String,
    pub source: FunctionSource,
    /// The add-in's file, the VBA module or the namespace that has it.
    #[serde(default)]
    pub origin: String,
    /// The category that Insert Function lists it under, by its name.
    pub category: String,
    #[serde(default)]
    pub description: String,
    /// Where more help is: a web address, or a help file and topic. Empty when its author gave none.
    #[serde(default)]
    pub help_topic: String,
    /// Empty also where the author said nothing of the arguments.
    #[serde(default)]
    pub arguments: Vec<FunctionArgument>,
}

impl FunctionFacts {
    /// The web page that explains the function. A help file opens in no browser, and neither does a page's own script.
    pub fn web_help(&self) -> Option<&str> {
        web_page(&self.help_topic)
    }
}

/// The text itself when it is a web address.
pub fn web_page(topic: &str) -> Option<&str> {
    ["https://", "http://"].iter()
        .any(|scheme| topic.get(..scheme.len()).is_some_and(|start| start.eq_ignore_ascii_case(scheme)))
        .then_some(topic)
}

/// The functions of the workbook on show, in the order of their names.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FunctionList {
    pub functions: Vec<FunctionFacts>,
}
