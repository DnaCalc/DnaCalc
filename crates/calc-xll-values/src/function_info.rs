//! The descriptions of functions that ExcelDna.IntelliSense reads from an XML document: an `.intellisense.xml` file beside
//! the add-in or workbook, or a custom XML item in the workbook. DNA Calc shows them itself, so it finds them in the same
//! places (docs/architecture/ADDIN_INTELLISENSE.md).

use calc_fml::{CallableDocs, CallableParameter};
use calc_xml::{XmlElement, XmlEvent, XmlPart};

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

#[cfg(test)]
mod tests {
    use super::*;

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
