//! Host provisions shared by availability checks and portability reports.

use crate::{CellInput, HostState};
use calc_fml::syntax::{SyntaxChild, SyntaxKind, SyntaxNode, parse_formula};
use std::collections::BTreeMap;

pub use calc_catalogue::FormulaHostNeed;
pub use calc_object_model::{
    descriptor::Need,
    policy::{HostKind, HostProfile, Provision},
};

/// One host-reach formula feature found in a workbook's cells, defined names or external links
/// (PORTABLE_EXECUTION.md 7.3, dc-xy16l).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkbookFormulaNeed {
    /// Canonical feature label (e.g. `CELL("filename")`, `INFO("directory")`, `RTD`, `ExternalLink`).
    pub feature: String,
    /// Host facilities required by this feature.
    pub needs: Vec<FormulaHostNeed>,
    /// Number of formula sites (or external link entries) referencing this feature.
    pub occurrences: usize,
    /// First location where the feature appeared (`Sheet1!A1`, `Name:Foo`, `ExternalBook[1]`).
    pub sample_location: String,
}

impl WorkbookFormulaNeed {
    /// Worst-case provision across all needs of this feature for `profile`.
    pub fn provision(&self, profile: &HostProfile) -> Provision {
        self.needs
            .iter()
            .map(|need| formula_need_provision(*need, profile))
            .min()
            .unwrap_or(Provision::Native)
    }

    /// Execution-policy capability keys implicated by this feature (`GUARDED_EXECUTION.md` 4.1).
    pub fn reach_keys(&self) -> Vec<&'static str> {
        let mut out = Vec::new();
        for need in &self.needs {
            if let Some(key) = need.reach_key()
                && !out.contains(&key)
            {
                out.push(key);
            }
        }
        out
    }
}

/// Map a worksheet-function host need to a host profile's provision (`PORTABLE_EXECUTION.md` 7.3).
pub fn formula_need_provision(need: FormulaHostNeed, profile: &HostProfile) -> Provision {
    match need {
        FormulaHostNeed::WindowsPath => profile.provision(Need::WindowsPath),
        FormulaHostNeed::FileTree => profile.provision(Need::FileTree),
        FormulaHostNeed::Identity => profile.provision(Need::Identity),
        FormulaHostNeed::Clock => profile.provision(Need::Clock),
        FormulaHostNeed::Network => profile.provision(Need::Network),
        FormulaHostNeed::OpenExternal => profile.provision(Need::OpenExternal),
        FormulaHostNeed::OsCom => profile.provision(Need::OsCom),
        FormulaHostNeed::NativeCode => profile.provision(Need::NativeLibrary),
        FormulaHostNeed::Dde => profile.provision(Need::Dde),
        // External cloud services (STOCKHISTORY/PY/COPILOT/TRANSLATE/DETECTLANGUAGE) and external
        // OLAP data connections are refused on every host, Windows included.
        FormulaHostNeed::DataConnection | FormulaHostNeed::ExternalService => Provision::Reject,
    }
}

/// Scan every formula cell, defined name and external workbook link in `host` for host-reach
/// worksheet functions and links (PORTABLE_EXECUTION.md 7.3, dc-xy16l).
pub fn scan_workbook_formulas(host: &HostState) -> Vec<WorkbookFormulaNeed> {
    let mut found: BTreeMap<String, WorkbookFormulaNeed> = BTreeMap::new();
    let mut record = |feature: String, needs: &[FormulaHostNeed], location: &str| {
        if needs.is_empty() {
            return;
        }
        let entry = found
            .entry(feature.clone())
            .or_insert_with(|| WorkbookFormulaNeed {
                feature,
                needs: needs.to_vec(),
                occurrences: 0,
                sample_location: location.to_owned(),
            });
        entry.occurrences += 1;
        for need in needs {
            if !entry.needs.contains(need) {
                entry.needs.push(*need);
            }
        }
    };

    for sheet in host.model().sheets() {
        let sheet_name = sheet.name().text().to_string_lossy();
        if let Some(cells) = host.model().sheet_cells(sheet.id()) {
            for (cell, input) in cells {
                let CellInput::Formula(formula) = input else {
                    continue;
                };
                let location = format!(
                    "{sheet_name}!{}{}",
                    column_letters(cell.column()),
                    cell.row()
                );
                let rendered = formula.rendered().to_string_lossy();
                scan_formula_text(&rendered, &location, &mut record);
                scan_function_values(host, cell, &location, &mut record);
            }
        }
    }

    for defined in host.model().definitions().names() {
        let location = format!("Name:{}", defined.name);
        scan_formula_text(&defined.formula, &location, &mut record);
    }

    for (index, book) in host.model().definitions().external_books() {
        let target = book
            .target
            .as_deref()
            .or(book.absolute_target.as_deref())
            .or(book.file_name.as_deref())
            .unwrap_or("");
        let lower = target.to_ascii_lowercase();
        let needs: &[FormulaHostNeed] =
            if lower.starts_with("http://") || lower.starts_with("https://") {
                &[FormulaHostNeed::Network]
            } else {
                &[FormulaHostNeed::FileTree, FormulaHostNeed::WindowsPath]
            };
        let location = format!("ExternalBook[{index}]");
        record("ExternalLink".to_owned(), needs, &location);
    }

    found.into_values().collect()
}

/// One thing outside the workbook's cells that a formula asks for.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum FormulaReach {
    /// A worksheet function that needs a host facility, as [`WorkbookFormulaNeed::feature`] names it.
    Feature {
        /// The function, with its first argument where that decides what is needed.
        label: String,
        /// The host facilities it needs.
        needs: Vec<FormulaHostNeed>,
    },
    /// A function no catalogue holds: an add-in's, a macro project's, or one nobody registered.
    Function {
        /// The name as the formula calls it.
        name: String,
        /// The runtime that provides it here; `None` when none does.
        provider: Option<calc_fml::CallableProvider>,
        /// Where it comes from, for people: the add-in or workbook file.
        origin: Option<String>,
    },
    /// Cells or names of another workbook, by the link's target.
    Workbook(String),
}

/// What the formula at `at` asks of anything but the workbook's cells, in arguments that may never
/// be asked for and in the defined names it uses included. Empty for a formula not bound yet.
pub fn formula_reach(host: &HostState, at: calc_value::CellKey) -> Vec<FormulaReach> {
    let mut found = std::collections::BTreeSet::new();
    let Some(CellInput::Formula(formula)) = host.model().cell(at) else {
        return Vec::new();
    };
    let mut linked = false;
    let mut record = |label: String, needs: &[FormulaHostNeed], _: &str| {
        if label == "ExternalLink" {
            linked = true;
        } else {
            found.insert(FormulaReach::Feature { label, needs: needs.to_vec() });
        }
    };
    let text = formula.rendered().to_string_lossy();
    scan_formula_text(&text, "", &mut record);
    scan_function_values(host, at, "", &mut record);
    let mut called = unheld_calls(&text);
    let (placed, dynamic) = host.dependency_inputs(at).unwrap_or_default();
    let mut names: Vec<_> = placed.iter().chain(dynamic).filter_map(|read| match read {
        calc_engine::Prerequisite::Name(name) => Some(*name),
        _ => None,
    }).collect();
    let mut seen = std::collections::BTreeSet::new();
    while let Some(name) = names.pop() {
        if seen.insert(name) {
            if let Some(node) = host.name_node(name) {
                scan_formula_text(&node.definition().formula, "", &mut record);
                called.extend(unheld_calls(&node.definition().formula));
            }
            names.extend(host.dependency_name_children(name));
        }
    }
    // A call of a name nothing provides is compiled as #NAME?, or not at all.
    let names = host.model().definitions().name_table();
    for name in called {
        let scopes = [calc_doc_model::NameScope::Sheet(at.sheet()), calc_doc_model::NameScope::Workbook];
        if host.functions.provided_by(None, &name).is_none()
            && scopes.into_iter().all(|scope| names.lookup(scope, &name).is_none())
        {
            found.insert(FormulaReach::Function { name, provider: None, origin: None });
        }
    }
    let Some(instance) = host.engine.node_at(at).and_then(|node| host.engine.instance(node)) else {
        return found.into_iter().collect();
    };
    let plan = instance.plan();
    for (name, source) in plan.user_call_sources() {
        let target = source.and_then(|source| source.target.as_deref());
        linked &= source.is_none();
        let registered = host.functions.provided_by(target, name);
        found.insert(FormulaReach::Function {
            name: name.to_uppercase(),
            provider: registered.and_then(|(kind, _)| kind),
            origin: registered.and_then(|(_, origin)| origin).or(target).map(str::to_owned),
        });
    }
    let definitions = host.model().definitions();
    for operand in plan.external_references() {
        use calc_fml::reference::ExternalBookRef;
        linked = false;
        found.insert(FormulaReach::Workbook(match &operand.book {
            ExternalBookRef::File(name) => name.clone(),
            ExternalBookRef::Number(number) => definitions
                .external_books()
                .find(|(index, _)| index == number)
                .and_then(|(_, book)| book.file_name.clone().or_else(|| book.target.clone()))
                .unwrap_or_else(|| format!("[{number}]")),
        }));
    }
    if linked {
        found.insert(FormulaReach::Workbook(String::new()));
    }
    found.into_iter().collect()
}

/// How a function that needs a host facility is named, with its first argument where that decides
/// what is needed.
fn feature(name: &str, first_string_arg: Option<&str>) -> String {
    let bare = calc_catalogue::file_unprefixed(name).to_ascii_uppercase();
    if !matches!(bare.as_str(), "CELL" | "INFO") {
        return bare;
    }
    match first_string_arg {
        Some(arg) => format!("{bare}({:?})", arg.trim().to_ascii_lowercase()),
        None => format!("{bare}(<dynamic>)"),
    }
}

/// The functions the bound formula at `at` hands on by name for another to call, whose needs are its
/// own too: `=MAP(A1:A3,WEBSERVICE)`, `=LET(f,WEBSERVICE,f(A1))`. The compiled plan tells such a name
/// from a defined name, a LET name or a parameter spelled the same. Its arguments are not known.
fn scan_function_values(
    host: &HostState,
    at: calc_value::CellKey,
    location: &str,
    record: &mut impl FnMut(String, &[FormulaHostNeed], &str),
) {
    let Some(instance) = host.engine.node_at(at).and_then(|node| host.engine.instance(node)) else {
        return;
    };
    for target in instance.plan().function_values() {
        let needs = calc_catalogue::host_needs_for_call(target.spelling(), None);
        if !needs.is_empty() {
            record(feature(target.spelling(), None), needs, location);
        }
    }
}

fn scan_formula_text(
    text: &str,
    location: &str,
    record: &mut impl FnMut(String, &[FormulaHostNeed], &str),
) {
    let tree = parse_formula(text);
    let mut stack: Vec<&SyntaxNode> = vec![tree.root()];
    while let Some(node) = stack.pop() {
        match node.kind() {
            SyntaxKind::CallExpr => {
                if let Some(name) = call_name(node) {
                    let first_str = first_string_literal_arg(node);
                    let needs = calc_catalogue::host_needs_for_call(&name, first_str.as_deref());
                    if !needs.is_empty() {
                        record(feature(&name, first_str.as_deref()), needs, location);
                    }
                }
            }
            SyntaxKind::QualifiedReferenceExpr => {
                let raw = node.text();
                if let Some((qualifier, _)) = raw.split_once('!') {
                    if qualifier.contains('|') {
                        record("DDE".to_owned(), &[FormulaHostNeed::Dde], location);
                    } else if qualifier.contains('[') && qualifier.contains(']') {
                        let lower = qualifier.to_ascii_lowercase();
                        let needs: &[FormulaHostNeed] =
                            if lower.contains("http://") || lower.contains("https://") {
                                &[FormulaHostNeed::Network]
                            } else {
                                &[FormulaHostNeed::FileTree, FormulaHostNeed::WindowsPath]
                            };
                        record("ExternalLink".to_owned(), needs, location);
                    }
                }
            }
            _ => {}
        }
        for child in node.children().iter().rev() {
            if let SyntaxChild::Node(inner) = child {
                stack.push(inner);
            }
        }
    }
}

/// The functions a formula calls by a name no catalogue holds, in upper case. A name the formula
/// also writes without a call is one of its own, as `f` in `=LET(f,LAMBDA(x,x+1),f(2))`.
fn unheld_calls(text: &str) -> std::collections::BTreeSet<String> {
    let tree = parse_formula(text);
    let mut called = std::collections::BTreeSet::new();
    let mut own = std::collections::BTreeSet::new();
    let mut stack: Vec<&SyntaxNode> = vec![tree.root()];
    while let Some(node) = stack.pop() {
        match node.kind() {
            SyntaxKind::CallExpr => called.extend(call_name(node).filter(|name| {
                !name.contains('!') && calc_catalogue::named(calc_catalogue::file_unprefixed(name)).is_none()
            }).map(|name| name.to_uppercase())),
            SyntaxKind::IdentifierExpr => {
                own.insert(node.text().trim().to_uppercase());
            }
            _ => {}
        }
        stack.extend(node.child_nodes());
    }
    called.retain(|name| !own.contains(name));
    called
}

fn call_name(call: &SyntaxNode) -> Option<String> {
    for child in call.children() {
        match child {
            SyntaxChild::Token(token) => {
                let text = token.text().trim();
                if !text.is_empty() && text != "(" {
                    return Some(text.to_owned());
                }
            }
            SyntaxChild::Node(node) if node.kind() != SyntaxKind::ArgumentList => {
                let text = node.text();
                let trimmed = text.trim();
                if !trimmed.is_empty() {
                    return Some(trimmed.to_owned());
                }
            }
            _ => {}
        }
    }
    None
}

fn first_string_literal_arg(call: &SyntaxNode) -> Option<String> {
    let args = call
        .child_nodes()
        .find(|child| child.kind() == SyntaxKind::ArgumentList)?;
    let first = args.child_nodes().next()?;
    let literal = match first.kind() {
        SyntaxKind::StringLiteralExpr => first,
        SyntaxKind::GroupingExpr => first
            .child_nodes()
            .find(|child| child.kind() == SyntaxKind::StringLiteralExpr)?,
        _ => return None,
    };
    let text = literal.text();
    let inner = text.trim().strip_prefix('"')?.strip_suffix('"')?;
    Some(inner.replace("\"\"", "\""))
}

fn column_letters(mut column: u32) -> String {
    let mut letters = Vec::new();
    while column > 0 {
        column -= 1;
        letters.push(b'A' + (column % 26) as u8);
        column /= 26;
    }
    letters.reverse();
    String::from_utf8(letters).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::{
        FormulaHostNeed, HostKind, HostProfile, Provision, formula_need_provision,
        scan_workbook_formulas,
    };
    use crate::{HostOptions, HostSession, MemorySource, OpenPolicy, SkinIntent, blank_package};
    use calc_value::CellKey;
    use std::sync::Arc;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn scan_workbook_formulas_classifies_host_reach_and_maps_all_seven_hosts() {
        let source = Arc::new(MemorySource::new(blank_package()).named("Scan.xlsx"));
        let mut session = HostSession::open(source, &OpenPolicy::default(), HostOptions::default())
            .expect("blank opens");
        let sheet = session.host().sheets()[0].id();
        let formulas = [
            (1, r#"=SUM(1, 2)"#),
            (2, r#"=CELL("row", A1)"#),
            (3, r#"=CELL("filename", A1)"#),
            (4, r#"=INFO("directory")"#),
            (5, r#"=INFO("osversion")"#),
            (6, r#"=WEBSERVICE("https://example.com")"#),
            (7, r#"=RTD("demo.rtd",,"topic")"#),
            (8, r#"=STOCKHISTORY("MSFT")"#),
            (9, r#"=IMPORTCSV("C:\Data\in.csv")"#),
            (10, r#"=[1]Sheet1!A1"#),
        ];
        for (row, text) in formulas {
            session.dispatch(SkinIntent::EnterCell {
                at: CellKey::new(sheet, row, 1).unwrap(),
                text: text.into(),
            });
        }

        let found = scan_workbook_formulas(session.host());
        let by_feature = |name: &str| {
            found
                .iter()
                .find(|item| item.feature == name)
                .unwrap_or_else(|| panic!("missing feature {name} in {found:?}"))
        };

        // Pure formulas (SUM, CELL("row")) add no host-reach needs.
        assert!(
            found
                .iter()
                .all(|item| !item.feature.contains("SUM") && !item.feature.contains("row"))
        );

        assert_eq!(
            by_feature(r#"CELL("filename")"#).needs,
            vec![FormulaHostNeed::WindowsPath]
        );
        assert_eq!(
            by_feature(r#"INFO("directory")"#).needs,
            vec![FormulaHostNeed::WindowsPath]
        );
        assert_eq!(
            by_feature(r#"INFO("osversion")"#).needs,
            vec![FormulaHostNeed::Identity]
        );
        assert_eq!(
            by_feature("WEBSERVICE").needs,
            vec![FormulaHostNeed::Network]
        );
        assert_eq!(by_feature("RTD").needs, vec![FormulaHostNeed::OsCom]);
        assert_eq!(
            by_feature("STOCKHISTORY").needs,
            vec![FormulaHostNeed::ExternalService]
        );
        assert_eq!(
            by_feature("IMPORTCSV").needs,
            vec![FormulaHostNeed::FileTree, FormulaHostNeed::WindowsPath]
        );
        assert_eq!(
            by_feature("ExternalLink").needs,
            vec![FormulaHostNeed::FileTree, FormulaHostNeed::WindowsPath]
        );

        // A function handed on by name is reached too; a LET name spelled like one is not one.
        let reached = |session: &HostSession, row: u32| {
            super::formula_reach(session.host(), CellKey::new(sheet, row, 1).unwrap())
        };
        let webservice = super::FormulaReach::Feature {
            label: "WEBSERVICE".to_owned(),
            needs: vec![FormulaHostNeed::Network],
        };
        for (row, text, expected) in [
            (12, "=MAP(B1:B3,WEBSERVICE)", vec![webservice.clone()]),
            (22, "=LET(f,WEBSERVICE,f(B1))", vec![webservice]),
            (32, "=LET(WEBSERVICE,1,WEBSERVICE+1)", vec![]),
            (42, "=MAP(B1:B3,ABS)", vec![]),
        ] {
            let at = CellKey::new(sheet, row, 1).unwrap();
            assert!(session.dispatch(SkinIntent::EnterCell { at, text: text.into() }).accepted());
            assert_eq!(reached(&session, row), expected, "{text}");
        }
        let count = scan_workbook_formulas(session.host())
            .into_iter()
            .find(|item| item.feature == "WEBSERVICE")
            .map(|item| item.occurrences);
        assert_eq!(count, Some(3), "one call and two uses by name");

        // Verify per-host provisions across all 7 host kinds.
        for kind in HostKind::ALL {
            let profile = HostProfile::new(kind);
            assert_eq!(
                by_feature("STOCKHISTORY").provision(&profile),
                Provision::Reject,
                "cloud services reject on every host including Windows ({kind:?})"
            );
            assert_eq!(
                by_feature("RTD").provision(&profile),
                if kind == HostKind::Windows {
                    Provision::Native
                } else {
                    Provision::Reject
                },
                "{kind:?}"
            );
            assert_eq!(
                formula_need_provision(FormulaHostNeed::Network, &profile),
                match kind {
                    HostKind::WebWasm => Provision::Mediated,
                    HostKind::Wasi => Provision::Reject,
                    _ => Provision::Native,
                },
                "{kind:?}"
            );
        }
    }
}
