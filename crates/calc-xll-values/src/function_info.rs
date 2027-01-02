//! The descriptions of functions that ExcelDna.IntelliSense reads from an XML document: an `.intellisense.xml` file beside
//! the add-in or workbook, or a custom XML item in the workbook. DNA Calc shows them itself, so it finds them in the same
//! places (docs/architecture/ADDIN_INTELLISENSE.md).

use calc_fml::{CallableDocs, CallableParameter};
use calc_value::{CalcValue, fold_workbook_name};
use calc_xml::{XmlElement, XmlEvent, XmlPart};
use std::collections::BTreeMap;

/// The namespace of the document.
pub const FUNCTION_INFO_NAMESPACE: &str = "http://schemas.excel-dna.net/intellisense/1.0";

/// What the file of `path` is called that describes its functions: the extension gives way to `.intellisense.xml`.
pub fn function_info_file(path: &str) -> String {
    let name = path.rfind(['/', '\\']).map_or(0, |at| at + 1);
    let stem = path[name..].rfind('.').map_or(path.len(), |at| name + at);
    format!("{}.intellisense.xml", &path[..stem])
}

/// A help topic without the `!0` that Excel wants behind a web address.
pub(crate) fn help_topic(text: &str) -> String {
    let text = text.trim();
    let web = ["http://", "https://", "file://"].iter().any(|start| text.starts_with(start));
    text.strip_suffix("!0").filter(|_| web).unwrap_or(text).to_owned()
}

/// The functions that the document describes, in its order. A document of another kind describes none.
pub fn function_info(document: &[u8]) -> Result<Vec<CallableDocs>, String> {
    let part = XmlPart::from_bytes("intellisense.xml", document.to_vec());
    let mut reader = part.reader();
    let mut found: Vec<CallableDocs> = Vec::new();
    // The names of the elements that are open.
    let mut open: Vec<String> = Vec::new();
    while let Some(event) = reader.next_event().map_err(|why| why.to_string())? {
        match event {
            XmlEvent::Start(element) => {
                let local = if element.name.namespace.as_deref() == Some(FUNCTION_INFO_NAMESPACE) {
                    element.name.local.as_str()
                } else {
                    ""
                };
                let text = |element: &XmlElement, name: &str| element.attribute(name).unwrap_or_default().trim().to_owned();
                let parents: Vec<&str> = open.iter().map(String::as_str).collect();
                match (parents.as_slice(), local) {
                    (["IntelliSense", "FunctionInfo"], "Function") => found.push(CallableDocs {
                        name: text(&element, "Name"),
                        description: text(&element, "Description"),
                        help_topic: help_topic(&text(&element, "HelpTopic")),
                        parameters: Vec::new(),
                    }),
                    (["IntelliSense", "FunctionInfo", "Function"], "Argument") => {
                        if let Some(function) = found.last_mut() {
                            function.parameters.push(CallableParameter::named(&text(&element, "Name"), text(&element, "Description")));
                        }
                    }
                    _ => {}
                }
                open.push(local.to_owned());
            }
            XmlEvent::End(_) => {
                open.pop();
            }
            _ => {}
        }
    }
    found.retain(|function| !function.name.is_empty());
    for function in &mut found {
        function.parameters = CallableParameter::with_dots(std::mem::take(&mut function.parameters));
    }
    Ok(found)
}

/// The functions that a worksheet named `_IntelliSense_` describes, from the texts of its used cells row by row: `FunctionInfo`
/// in the first cell, then for each function its name, description, help topic, and the name and description of each argument.
pub fn function_info_rows(rows: &[Vec<String>]) -> Vec<CallableDocs> {
    let Some((head, rows)) = rows.split_first() else { return Vec::new() };
    if !head.first().is_some_and(|text| text.eq_ignore_ascii_case("FunctionInfo")) {
        return Vec::new();
    }
    rows.iter()
        .filter_map(|row| {
            let text = |column: usize| row.get(column).map(|text| text.trim()).unwrap_or_default();
            let parameters = (3..row.len()).step_by(2).filter(|&column| !text(column).is_empty())
                .map(|column| CallableParameter::named(text(column), text(column + 1)))
                .collect();
            (!text(0).is_empty()).then(|| CallableDocs {
                name: text(0).to_owned(),
                description: text(1).to_owned(),
                help_topic: help_topic(text(2)),
                parameters: CallableParameter::with_dots(parameters),
            })
        })
        .collect()
}

/// Whether an add-in registers this name for ExcelDna.IntelliSense to ask what it says of its functions:
/// `RegistrationInfo_` and a GUID made from the add-in's path. Excel-DNA and xlOil do.
pub fn is_registration_info(name: &str) -> bool {
    name.get(..17).is_some_and(|start| start.eq_ignore_ascii_case("RegistrationInfo_"))
}

/// What an add-in's [registration information](is_registration_info) has said of its functions so far.
///
/// It is asked with the version of its last answer, -1 at first. The answer is an array: the add-in's path and the version
/// in the first row, and the arguments of `xlfRegister` in each row that begins with an empty cell. Anything else means
/// that nothing is new. Excel-DNA answers with all its functions, xlOil with each function only once, so what it said
/// before stays.
#[derive(Clone, Debug, Default)]
pub struct ToldDescriptions {
    version: Option<f64>,
    functions: BTreeMap<String, CallableDocs>,
}

impl ToldDescriptions {
    /// The argument to ask with.
    pub fn question(&self) -> CalcValue {
        CalcValue::number(self.version.unwrap_or(-1.))
    }

    pub fn take(&mut self, answer: &CalcValue) {
        let Some(rows) = answer.as_array() else { return };
        let Some(version) = rows.get(0, 1).and_then(CalcValue::as_number) else { return };
        self.version = Some(version);
        for row in (1..).map_while(|row| rows.row_slice(row)) {
            // Every row is as wide as the widest. Column 5 says that it is a command.
            let end = row.iter().rposition(|value| value.as_text().is_some()).map_or(0, |last| last + 1);
            let command = row.get(5).and_then(CalcValue::as_number) == Some(2.);
            let Some(name) = row.get(3).and_then(CalcValue::as_text).map(|name| name.to_string_lossy()) else { continue };
            if !row[0].is_empty() || command || name.is_empty() {
                continue;
            }
            let docs = crate::registration_docs(&row[..end]);
            let text = |texts: &[String], index: usize| texts.get(index).cloned().unwrap_or_default();
            let parameters = (0..docs.argument_names.len())
                .map(|index| CallableParameter::named(&text(&docs.argument_names, index), text(&docs.argument_help, index)))
                .collect();
            // xlOil has the category in this place. A help topic is a web address or `file!number`.
            let topic = Some(docs.help_topic).filter(|topic| topic.contains('!') || topic.contains("://"));
            self.functions.insert(fold_workbook_name(&name), CallableDocs {
                name,
                description: docs.function_help,
                help_topic: help_topic(&topic.unwrap_or_default()),
                parameters: CallableParameter::with_dots(parameters),
            });
        }
    }

    /// What it said of the functions that are its own by `own`. It may name some that another add-in has now.
    pub fn of(&self, own: impl Fn(&str) -> bool) -> Vec<CallableDocs> {
        self.functions.values().filter(|docs| own(&docs.name)).cloned().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn an_add_in_tells_of_its_functions_when_asked() {
        use calc_value::{CalcArray, ExcelText, WorksheetErrorCode};
        let text = |text: &str| CalcValue::text(ExcelText::from_interop_assignment(text));
        // As xlOil fills it: #N/A where it says nothing.
        let answer = |version: f64, rows: &[&[(usize, &str)]]| {
            let mut cells = vec![vec![CalcValue::error(WorksheetErrorCode::NA); 13]; rows.len() + 1];
            (cells[0][0], cells[0][1]) = (text("Adder.xll"), CalcValue::number(version));
            for (row, given) in cells[1..].iter_mut().zip(rows) {
                row[0] = CalcValue::empty();
                given.iter().for_each(|&(column, given)| row[column] = text(given));
            }
            cells
        };
        let array = |cells| CalcValue::array(CalcArray::from_rows(cells).unwrap());
        assert!(is_registration_info("registrationinfo_0a") && !is_registration_info("RegistrationInfo"));

        let mut told = ToldDescriptions::default();
        assert_eq!(told.question(), CalcValue::number(-1.));
        let mut first = answer(0., &[
            &[(3, "Add"), (4, "first,[second],..."), (8, "https://example.com/add!0"), (9, "Adds"), (10, "The one"), (11, "The other.#")],
            &[(3, "Run"), (9, "A command")],
            &[(3, "Skipped"), (9, "The row does not begin with an empty cell")],
        ]);
        first[2][5] = CalcValue::number(2.);
        first[3][0] = text("something");
        told.take(&array(first));
        let all = told.of(|_| true);
        assert_eq!((all.len(), all[0].description.as_str(), all[0].help_topic.as_str()), (1, "Adds", "https://example.com/add"));
        let second = &all[0].parameters[1];
        assert_eq!((second.label().as_str(), second.description.as_str(), second.repeats), ("[second]", "The other.", true));

        // No news, and then news of another function only.
        assert_eq!(told.question(), CalcValue::number(0.));
        told.take(&CalcValue::error(WorksheetErrorCode::Num));
        told.take(&array(answer(1., &[&[(3, "Late"), (8, "My category")]])));
        assert_eq!(told.question(), CalcValue::number(1.));
        assert_eq!(told.of(|_| true).iter().map(|f| (f.name.as_str(), f.help_topic.as_str())).collect::<Vec<_>>(),
            [("Add", "https://example.com/add"), ("Late", "")]);
        assert_eq!(told.of(|name| name == "Late").len(), 1);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn the_xml_document_describes_functions_and_their_arguments() {
        let document = br#"<IntelliSense xmlns="http://schemas.excel-dna.net/intellisense/1.0">
          <FunctionInfo>
            <Function Name=" AddThem " Description="Adds &amp; returns" HelpTopic="https://example.com/add!0">
              <Argument Name="tag" Description="The first" />
              <Argument Name="[Addend]" Description="The second" />
              <Argument Name="..." />
            </Function>
            <Function Name="Bare" HelpTopic="MyFile.chm!100" />
          </FunctionInfo>
        </IntelliSense>"#;
        let found = function_info(document).unwrap();
        assert_eq!(found.len(), 2);
        assert_eq!((found[0].name.as_str(), found[0].description.as_str()), ("AddThem", "Adds & returns"));
        assert_eq!(found[0].help_topic, "https://example.com/add");
        let last = &found[0].parameters[1];
        assert_eq!((last.label().as_str(), last.optional, last.repeats, found[0].parameters.len()), ("[Addend]", true, true, 2));
        assert_eq!(found[1].help_topic, "MyFile.chm!100");
        let other = br#"<IntelliSense xmlns="http://excel-dna.net/intellisense/1.0/"><FunctionInfo><Function Name="F"/></FunctionInfo></IntelliSense>"#;
        assert_eq!(function_info(other), Ok(Vec::new()));
        assert!(function_info(b"<IntelliSense").is_err());
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn the_worksheet_describes_functions_by_row() {
        let row = |cells: &[&str]| cells.iter().map(|cell| (*cell).to_owned()).collect::<Vec<_>>();
        let sheet = [
            row(&["functioninfo", "1.0"]),
            row(&["MyVBAFunction", "From the sheet", "http://example.com", "First", "The first", "Second"]),
            row(&["", "no name"]),
        ];
        let found = function_info_rows(&sheet);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].parameters.iter().map(|p| (p.name.as_str(), p.description.as_str())).collect::<Vec<_>>(),
            [("First", "The first"), ("Second", "")]);
        assert!(function_info_rows(&sheet[1..]).is_empty(), "the first cell must say FunctionInfo");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn the_file_stands_beside_the_add_in() {
        assert_eq!(function_info_file(r"C:\my.files\Adder64.xll"), r"C:\my.files\Adder64.intellisense.xml");
        assert_eq!(function_info_file("/my.files/adder"), "/my.files/adder.intellisense.xml");
    }
}
