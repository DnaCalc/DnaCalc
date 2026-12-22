//! What a workbook's file states of it as a document (dc-9d7pp).

use serde::{Deserialize, Serialize};

/// The document properties of the file as it was opened. What the file leaves out is `None`. Dates are
/// the file's own text, in the form of XML Schema's `dateTime`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct WorkbookProperties {
    pub title: Option<String>,
    pub subject: Option<String>,
    pub author: Option<String>,
    pub manager: Option<String>,
    pub company: Option<String>,
    pub category: Option<String>,
    pub tags: Option<String>,
    pub comments: Option<String>,
    pub status: Option<String>,
    pub last_modified_by: Option<String>,
    pub created: Option<String>,
    pub modified: Option<String>,
    pub last_printed: Option<String>,
    /// The program that wrote the file.
    pub program: Option<String>,
    /// Properties someone added, in the file's order.
    pub custom: Vec<CustomWorkbookProperty>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomWorkbookProperty {
    pub name: String,
    pub kind: WorkbookPropertyKind,
    /// The value as the file writes it.
    pub value: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum WorkbookPropertyKind {
    Text,
    Number,
    Date,
    YesNo,
}
