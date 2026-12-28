//! The architecture checks that every `cargo xtask accept` run performs before any case, whatever
//! the bead:
//!
//! - `dependencies` (plan section 1.3): the layering rules of `tools/xtask/architecture.json` on
//!   resolved cargo metadata with all features, for every shipped target triple
//!   (x86_64-pc-windows-msvc, x86_64-unknown-linux-gnu and wasm32-unknown-unknown, plus the host
//!   triple when it is none of them) on either host, over normal and build dependencies; and no
//!   portable package reaches a native-only one.
//! - `os-imports` (plan section 1.3, last rule): the non-test sources of the shipped targets (lib
//!   and bin) of portable packages name no denied std module (`std::fs`, `std::process`,
//!   `std::os`, `std::net`), declare no denied ABI (`extern "system"`) and carry no denied
//!   attribute (`#[link]`). Nor do they ask which processor they run on (PF.3, dc-cnd41): no
//!   processor-query intrinsic (`__cpuid`, `__cpuid_count`, `_xgetbv`), no `is_*_feature_detected!`
//!   macro, no `#[target_feature]` function attribute (also inside `cfg_attr`) and no `cpuid` or
//!   `xgetbv` instruction in an `asm!`; `cfg(target_feature = ...)` is a choice made when building
//!   and stays allowed. Build scripts run on the build host and never enter a library or
//!   browser build, so they are outside this source scan. No portable package depends directly
//!   (normal or build dependency) on a denied OS-binding crate on any shipped target, and none has
//!   one anywhere in its wasm32-unknown-unknown closure (normal dependencies); a transitive
//!   OS-binding crate on a native target (libc or rustix under a std-only crate) is allowed.
//!   A flagged transitive wasm edge is confirmed with the selected target's cargo tree:
//!   metadata can retain optional features activated by an inactive native target.
//! - `wasm-refusal`: every native-only package fails to compile for wasm32-unknown-unknown, with
//!   the error raised by a `compile_error!` in its own sources. Its wasm32 artifacts are removed
//!   first (`cargo clean -p`), so a cached success can never answer for this run's compile.
//! - `views` (UI plan U0.29): every `dna-view-*` package has a closure rule that forbids the workbook host
//!   crates, the shell and every other view; the level-zero packages forbid every view above them; and a
//!   composed view (Classic) depends on the kit alone and holds one declaration. See [`views`].
//!
//! `architecture.json` also names the places that break `dependencies` or `os-imports` on purpose, each with its reason:
//! `file_exceptions` one file and what it may use, `package_exceptions` one package, one target and which packages it may
//! take there. A new file or another use is still a finding, and so is an exception that nothing needs any more.
//!
//! The source scan does not follow `include!` or `include_str!`: a portable package that uses one,
//! in a shipped target or its build script, fails `os-imports` until a bead extends it to read the
//! included file. `include_bytes!` is allowed: raw bytes
//! are data, never imports or identifiers, and the grid's GDI advance table is read that way. So is
//! `include_str!` of a file whose name says that it is no Rust or assembly code ([`DATA_FILES`]).

pub mod views;

use crate::cargo::{self, Edge, Resolved, SHIPPED_TARGETS, WASM_TARGET, Workspace};
use crate::rust_source::{self, SourceFile};
use proc_macro2::{Delimiter, TokenStream, TokenTree};
use quote::ToTokens;
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use std::process::Command;

/// The reviewed rules and deny lists, relative to the workspace root.
pub const CONFIG_PATH: &str = "tools/xtask/architecture.json";

/// The result of one check, as the run prints it and the receipt records it.
pub struct CheckResult {
    pub name: &'static str,
    pub passed: bool,
    pub summary: String,
    pub findings: Vec<String>,
    pub details: Value,
}

impl CheckResult {
    pub fn new(name: &'static str, summary: String, findings: Vec<String>, details: Value) -> Self {
        CheckResult {
            name,
            passed: findings.is_empty(),
            summary,
            findings,
            details,
        }
    }

    fn unavailable(name: &'static str, why: &str) -> Self {
        CheckResult::new(
            name,
            format!("not checked: {why}"),
            vec![why.to_owned()],
            Value::Null,
        )
    }
}

pub struct Rule {
    pub package: String,
    pub direct: bool,
    pub forbidden: Vec<String>,
    forbid_apps: bool,
    reason: String,
}

pub struct Config {
    pub rules: Vec<Rule>,
    pub view_rules: views::ViewRules,
    os_binding_crates: BTreeSet<String>,
    os_import_paths: Vec<(String, String)>,
    os_import_abis: Vec<String>,
    os_import_attributes: Vec<String>,
    processor_checks: ProcessorChecks,
    file_exceptions: Exceptions,
    package_exceptions: Exceptions,
}

/// What breaks a rule on purpose: the place (a file, or `[target] package`) and what it uses there.
#[derive(Default)]
struct Exceptions(BTreeSet<(String, String)>);

impl Exceptions {
    fn parse(value: &Value, what: &str, keys: &[&str], place: fn(&Value) -> Option<String>) -> Result<Self, String> {
        let mut found = BTreeSet::new();
        for exception in value.as_array().ok_or_else(|| format!("{what} is not an array"))? {
            only_keys(exception, &[keys, &["allows", "reason"]].concat(), what)?;
            if exception["reason"].as_str().is_none_or(str::is_empty) {
                return Err(format!("an entry of {what} has no reason"));
            }
            let place = place(exception).ok_or_else(|| format!("an entry of {what} names no place"))?;
            for name in string_list(&exception["allows"], what)? {
                found.insert((place.clone(), name));
            }
        }
        Ok(Exceptions(found))
    }

    /// Whether `place` may use `name`. `used` collects the exceptions that something needs.
    fn allow(&self, place: &str, name: &str, used: &mut BTreeSet<(String, String)>) -> bool {
        let key = (place.to_owned(), name.to_owned());
        let allowed = self.0.contains(&key);
        if allowed {
            used.insert(key);
        }
        allowed
    }

    /// A finding for each exception that nothing needs, of those that `concerns` accepts by what they allow.
    fn unused(&self, used: &BTreeSet<(String, String)>, concerns: impl Fn(&str) -> bool) -> Vec<String> {
        self.0
            .difference(used)
            .filter(|(_, name)| concerns(name))
            .map(|(place, name)| format!("the exception of {place} for {name} is not needed any more: remove it from {CONFIG_PATH}"))
            .collect()
    }
}

/// The findings of one file without those its exceptions allow.
fn without_exceptions(
    file: &str,
    findings: Vec<String>,
    config: &Config,
    used: &mut BTreeSet<(String, String)>,
) -> Vec<String> {
    findings
        .into_iter()
        .filter(|finding| {
            // `<file>:<line>: <what>`
            let what = finding.strip_prefix(file).and_then(|rest| rest.split_once(": ")).map_or("", |(_, what)| what);
            !config.file_exceptions.allow(file, what, used)
        })
        .collect()
}

/// The processor checks the os-imports scan denies (PF.3): the calculation code never asks which
/// processor it runs on; a backend is chosen when the crate is built.
struct ProcessorChecks {
    /// Intrinsics that read the processor, denied wherever their name appears.
    functions: Vec<String>,
    /// Macro names as `<prefix>*<suffix>` patterns, denied wherever a matching name appears.
    macros: Vec<(String, String)>,
    /// Function attributes, denied as an attribute's name, also inside `cfg_attr`; the same word
    /// inside `cfg(...)` is a build-time choice and stays allowed.
    attributes: Vec<String>,
    /// Instruction mnemonics, denied in the string literals of an `asm!` or `global_asm!`.
    instructions: Vec<String>,
}

impl ProcessorChecks {
    fn parse(value: &Value) -> Result<ProcessorChecks, String> {
        let what = "processor_checks";
        only_keys(
            value,
            &["functions", "macros", "attributes", "instructions"],
            what,
        )?;
        let mut macros = Vec::new();
        for pattern in string_list(&value["macros"], "processor_checks.macros")? {
            let (prefix, suffix) = pattern
                .split_once('*')
                .filter(|(p, s)| !p.is_empty() && !s.is_empty() && !s.contains('*'))
                .ok_or_else(|| {
                    format!("processor_checks.macros entry {pattern} is not <prefix>*<suffix>")
                })?;
            macros.push((prefix.to_owned(), suffix.to_owned()));
        }
        Ok(ProcessorChecks {
            functions: string_list(&value["functions"], "processor_checks.functions")?,
            macros,
            attributes: string_list(&value["attributes"], "processor_checks.attributes")?,
            instructions: string_list(&value["instructions"], "processor_checks.instructions")?
                .into_iter()
                .map(|mnemonic| mnemonic.to_ascii_lowercase())
                .collect(),
        })
    }

    fn is_macro(&self, name: &str) -> bool {
        self.macros.iter().any(|(prefix, suffix)| {
            name.len() > prefix.len() + suffix.len()
                && name.starts_with(prefix.as_str())
                && name.ends_with(suffix.as_str())
        })
    }

    /// The number of denied names, for the summary line.
    fn len(&self) -> usize {
        self.functions.len() + self.macros.len() + self.attributes.len() + self.instructions.len()
    }
}

pub(crate) fn string_list(value: &Value, what: &str) -> Result<Vec<String>, String> {
    value
        .as_array()
        .ok_or_else(|| format!("{what} is not an array"))?
        .iter()
        .map(|item| {
            item.as_str()
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .ok_or_else(|| format!("{what} holds an item that is not a non-empty string"))
        })
        .collect()
}

pub(crate) fn only_keys(value: &Value, keys: &[&str], what: &str) -> Result<(), String> {
    let object = value
        .as_object()
        .ok_or_else(|| format!("{what} is not an object"))?;
    for key in keys {
        if !object.contains_key(*key) {
            return Err(format!("{what} has no \"{key}\""));
        }
    }
    match object.keys().find(|key| !keys.contains(&key.as_str())) {
        Some(key) => Err(format!("{what} has an unknown key \"{key}\"")),
        None => Ok(()),
    }
}

impl Config {
    pub fn parse(text: &str) -> Result<Config, String> {
        let value: Value =
            serde_json::from_str(text).map_err(|e| format!("{CONFIG_PATH} is not JSON: {e}"))?;
        only_keys(
            &value,
            &[
                "dependency_rules",
                "view_rules",
                "os_binding_crates",
                "os_import_paths",
                "os_import_abis",
                "os_import_attributes",
                "processor_checks",
                "file_exceptions",
                "package_exceptions",
            ],
            CONFIG_PATH,
        )?;
        let mut rules = Vec::new();
        for rule in value["dependency_rules"]
            .as_array()
            .ok_or("dependency_rules is not an array")?
        {
            let mut keys = vec!["package", "scope", "forbidden", "reason"];
            if rule.get("forbid_apps").is_some() {
                keys.push("forbid_apps");
            }
            only_keys(rule, &keys, "a dependency rule")?;
            let package = rule["package"]
                .as_str()
                .ok_or("a dependency rule has no package")?;
            let direct = match rule["scope"].as_str() {
                Some("direct") => true,
                Some("closure") => false,
                _ => {
                    return Err(format!(
                        "the rule for {package} has a scope other than \"direct\" or \"closure\""
                    ));
                }
            };
            rules.push(Rule {
                package: package.to_owned(),
                direct,
                forbidden: string_list(&rule["forbidden"], "a rule's forbidden list")?,
                forbid_apps: match rule.get("forbid_apps") {
                    None => false,
                    Some(value) => value.as_bool().ok_or("forbid_apps must be a boolean")?,
                },
                reason: rule["reason"]
                    .as_str()
                    .ok_or("a dependency rule has no reason")?
                    .to_owned(),
            });
        }
        let mut os_import_paths = Vec::new();
        for path in string_list(&value["os_import_paths"], "os_import_paths")? {
            let (krate, module) = path
                .split_once("::")
                .filter(|(k, m)| !k.is_empty() && !m.is_empty() && !m.contains("::"))
                .ok_or_else(|| format!("os_import_paths entry {path} is not <crate>::<module>"))?;
            os_import_paths.push((krate.to_owned(), module.to_owned()));
        }
        Ok(Config {
            rules,
            view_rules: views::ViewRules::parse(&value["view_rules"])?,
            os_binding_crates: string_list(&value["os_binding_crates"], "os_binding_crates")?
                .into_iter()
                .collect(),
            os_import_paths,
            os_import_abis: string_list(&value["os_import_abis"], "os_import_abis")?,
            os_import_attributes: string_list(
                &value["os_import_attributes"],
                "os_import_attributes",
            )?,
            processor_checks: ProcessorChecks::parse(&value["processor_checks"])?,
            file_exceptions: Exceptions::parse(&value["file_exceptions"], "file_exceptions", &["file"], |entry| {
                Some(entry["file"].as_str()?.to_owned())
            })?,
            package_exceptions: Exceptions::parse(
                &value["package_exceptions"],
                "package_exceptions",
                &["package", "target"],
                |entry| Some(format!("[{}] {}", entry["target"].as_str()?, entry["package"].as_str()?)),
            )?,
        })
    }

    fn load(root: &Path) -> Result<Config, String> {
        let path = root.join(CONFIG_PATH);
        let text =
            fs::read_to_string(&path).map_err(|e| format!("cannot read {CONFIG_PATH}: {e}"))?;
        Config::parse(&text)
    }
}

fn normal_or_build(edge: &Edge) -> bool {
    edge.normal || edge.build
}

fn normal_only(edge: &Edge) -> bool {
    edge.normal
}

type ResolvedTargets = Vec<(String, Result<Resolved, String>)>;
type Sources = BTreeMap<String, Result<Vec<SourceFile>, String>>;

/// The triples the dependency checks resolve: every shipped triple, plus the host triple when it
/// is none of them.
fn resolved_targets(ws: &Workspace) -> ResolvedTargets {
    let mut targets: Vec<String> = SHIPPED_TARGETS.iter().map(|t| (*t).to_owned()).collect();
    let mut resolved: ResolvedTargets = Vec::new();
    match cargo::rustc_version() {
        Ok((host, _)) if !targets.contains(&host) => targets.push(host),
        Ok(_) => {}
        Err(e) => resolved.push(("host".to_owned(), Err(e))),
    }
    for target in targets {
        let graph = Resolved::load(ws, &target);
        resolved.push((target, graph));
    }
    resolved
}

/// Runs the four checks in order. Logs of the cargo runs they start go to `log_dir`.
pub fn run_all(ws: &Workspace, log_dir: &Path) -> Vec<CheckResult> {
    let config = Config::load(&ws.root);
    let resolved = resolved_targets(ws);
    let parse = |roots: Vec<std::path::PathBuf>| rust_source::crate_sources(&ws.root, &roots);
    let sources: Sources = ws
        .members
        .iter()
        .map(|member| (member.name.clone(), parse(member.shipped_roots())))
        .collect();
    let build_sources: Sources = ws
        .members
        .iter()
        .map(|member| (member.name.clone(), parse(member.build_script_roots())))
        .collect();
    vec![
        match &config {
            Ok(config) => dependencies(ws, config, &resolved),
            Err(e) => CheckResult::unavailable("dependencies", e),
        },
        match &config {
            Ok(config) => os_imports(ws, config, &resolved, &sources, &build_sources),
            Err(e) => CheckResult::unavailable("os-imports", e),
        },
        wasm_refusal(ws, log_dir),
        match &config {
            Ok(config) => view_boundary(ws, config, &resolved, &sources),
            Err(e) => CheckResult::unavailable("views", e),
        },
    ]
}

/// The public composition boundary (UI plan U0.29): see [`views`].
fn view_boundary(ws: &Workspace, config: &Config, resolved: &ResolvedTargets, sources: &Sources) -> CheckResult {
    let rules = &config.view_rules;
    let members: Vec<String> = ws.members.iter().map(|member| member.name.clone()).collect();
    let mut findings = rules.coverage_findings(&config.rules, &members);
    let mut files = 0;
    for composed in &rules.composed {
        let Some(member) = ws.member(&composed.package) else { continue };
        for (target, graph) in resolved {
            if let Ok(graph) = graph {
                let direct = graph.reach(&member.id, normal_or_build, true);
                findings.extend(composed.dependency_findings(&direct).into_iter().map(|finding| format!("[{target}] {finding}")));
            }
        }
        match sources.get(&composed.package) {
            Some(Ok(parsed)) => {
                files += parsed.len();
                findings.extend(parsed.iter().flat_map(|file| composed.source_findings(file)));
            }
            Some(Err(e)) => findings.push(format!("{}: {e}", composed.package)),
            None => {}
        }
    }
    let views = members.iter().filter(|member| rules.is_view(member)).count();
    let summary = format!(
        "{views} view crates each covered by a closure rule, the level-zero ceiling, and {} composed view(s) held to one declaration ({files} source file(s))",
        rules.composed.len()
    );
    CheckResult::new("views", summary, findings, json!({ "views": views, "composed": rules.composed.iter().map(|view| &view.package).collect::<Vec<_>>() }))
}

fn target_names(resolved: &ResolvedTargets) -> String {
    resolved
        .iter()
        .map(|(target, _)| target.as_str())
        .collect::<Vec<_>>()
        .join(" and ")
}

fn dependencies(ws: &Workspace, config: &Config, resolved: &ResolvedTargets) -> CheckResult {
    let mut findings = match std::fs::read_to_string(ws.root.join("Cargo.lock")) {
        Ok(lock) => repeated_revisions(&lock),
        Err(e) => vec![format!("Cargo.lock: {e}")],
    };
    for member in &ws.members {
        if !member.is_portable() && !member.is_native_only() {
            findings.push(format!(
                "{} declares portability {:?}; expected \"portable\" or \"native-only\"",
                member.name, member.portability
            ));
        }
    }
    // A rule may forbid an outside package too, such as leptos; the lock file knows its name.
    let locked = std::fs::read_to_string(ws.root.join("Cargo.lock")).unwrap_or_default();
    let locked: BTreeSet<&str> =
        locked.lines().filter_map(|line| line.strip_prefix("name = \"")?.strip_suffix('"')).collect();
    for rule in &config.rules {
        if ws.member(&rule.package).is_none() {
            findings.push(format!("the rule for {} is for no workspace member", rule.package));
        }
        for name in rule.forbidden.iter().filter(|name| !locked.contains(name.as_str())) {
            findings.push(format!("the rule for {} names {name}, which Cargo.lock does not have", rule.package));
        }
    }
    let native_only: BTreeSet<&str> = ws
        .members
        .iter()
        .filter(|member| member.is_native_only())
        .map(|member| member.name.as_str())
        .collect();
    let mut used = BTreeSet::new();
    let mut details = Map::new();
    for (target, result) in resolved {
        let graph = match result {
            Ok(graph) => graph,
            Err(e) => {
                findings.push(format!("[{target}] {e}"));
                continue;
            }
        };
        let mut closures = Map::new();
        for member in &ws.members {
            let reach = graph.reach(&member.id, normal_or_build, false);
            let in_workspace: Vec<&String> = reach
                .iter()
                .filter(|name| ws.member(name).is_some())
                .collect();
            closures.insert(member.name.clone(), json!(in_workspace));
            if member.is_portable() {
                for name in reach
                    .iter()
                    .filter(|name| native_only.contains(name.as_str()))
                {
                    if config.package_exceptions.allow(&format!("[{target}] {}", member.name), name, &mut used) {
                        continue;
                    }
                    findings.push(format!(
                        "[{target}] portable {} has native-only {name} in its dependency closure (plan 1.3: native implementations do not enter portable library or browser builds)",
                        member.name
                    ));
                }
            }
        }
        for rule in &config.rules {
            let Some(member) = ws.member(&rule.package) else {
                continue;
            };
            let reach = graph.reach(&member.id, normal_or_build, rule.direct);
            let mut forbidden = rule.forbidden.iter().collect::<BTreeSet<_>>();
            if rule.forbid_apps {
                let apps = ws.root.join("apps");
                forbidden.extend(ws.members.iter().filter(|member| member.dir.starts_with(&apps)).map(|member| &member.name));
            }
            for forbidden in forbidden.into_iter().filter(|name| reach.contains(*name)) {
                let relation = if rule.direct {
                    "depends directly on"
                } else {
                    "has in its dependency closure"
                };
                findings.push(format!(
                    "[{target}] {} {relation} {forbidden} ({})",
                    rule.package, rule.reason
                ));
            }
        }
        details.insert(target.clone(), json!({ "workspace_closures": closures }));
    }
    findings.extend(config.package_exceptions.unused(&used, |name| !config.os_binding_crates.contains(name)));
    let summary = format!(
        "{} layering rules and the portable/native-only rule over normal and build dependencies with all features, on {}",
        config.rules.len(),
        target_names(resolved)
    );
    let details = json!({
        "targets": resolved.iter().map(|(target, _)| target.as_str()).collect::<Vec<_>>(),
        "by_target": details,
    });
    CheckResult::new("dependencies", summary, findings, details)
}

/// Our own repositories that the lock file takes from more than one commit. CalcForms compiles its VBA with CalcVBA to an
/// image that DNA Calc loads with CalcVBA, so all of them must have the same one.
fn repeated_revisions(lock: &str) -> Vec<String> {
    let mut commits: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for line in lock.lines() {
        let Some(source) = line.strip_prefix("source = \"git+https://github.com/DnaCalc/") else { continue };
        if let Some((repository, commit)) = source.trim_end_matches('"').split_once('#') {
            let name = repository.split(['.', '?']).next().unwrap_or(repository);
            commits.entry(name).or_default().insert(commit);
        }
    }
    let repeated = commits.into_iter().filter(|(_, commits)| commits.len() > 1);
    repeated.map(|(name, commits)| {
        let commits: Vec<_> = commits.into_iter().collect();
        format!("Cargo.lock takes {name} from {}: name one revision everywhere, also in CalcForms", commits.join(" and "))
    }).collect()
}

/// The macros that read another file into the crate as code or text, which the source scans do
/// not follow.
const INCLUDE_MACROS: [&str; 2] = ["include", "include_str"];

/// Files that a program reads as text: nothing in them is compiled into it.
const DATA_FILES: [&str; 8] = [".tsv", ".csv", ".txt", ".json", ".md", ".css", ".js", ".html"];

/// Whether the arguments of an `include_str!` are one plain name of a data file.
fn names_a_data_file(arguments: Option<&TokenTree>) -> bool {
    let Some(TokenTree::Group(group)) = arguments else { return false };
    let mut tokens = group.stream().into_iter();
    let (Some(TokenTree::Literal(name)), None) = (tokens.next(), tokens.next()) else { return false };
    let name = name.to_string();
    DATA_FILES.iter().any(|end| name.trim_end_matches('"').ends_with(end))
}

/// Every `include!` or `include_str!` in one file's non-test tokens, with its
/// line. `check` names the check whose scan the macro defeats.
fn include_uses(file: &SourceFile, check: &str, found: &mut BTreeSet<(usize, String)>) {
    rust_source::each_level(file.syntax.to_token_stream(), &mut |tokens| {
        for i in 0..tokens.len() {
            if let Some(name) = rust_source::ident_text(tokens.get(i))
                && INCLUDE_MACROS.contains(&name.as_str())
                && matches!(tokens.get(i + 1), Some(TokenTree::Punct(p)) if p.as_char() == '!')
                && !(name == "include_str" && names_a_data_file(tokens.get(i + 2)))
            {
                found.insert((
                    rust_source::line_of(&tokens[i]),
                    format!(
                        "{name}! reads a file that {check} does not follow, so that file is unchecked"
                    ),
                ));
            }
        }
    });
}

fn shown(file: &SourceFile, found: BTreeSet<(usize, String)>) -> Vec<String> {
    found
        .into_iter()
        .map(|(line, what)| format!("{}:{line}: {what}", file.rel))
        .collect()
}

/// The include-macro findings of one file for `check`, in line order.
pub fn include_findings(file: &SourceFile, check: &str) -> Vec<String> {
    let mut found = BTreeSet::new();
    include_uses(file, check, &mut found);
    shown(file, found)
}

/// Every denied OS import, and every include macro, in one file's non-test tokens, one finding per
/// occurrence, in line order.
pub fn os_import_findings(file: &SourceFile, config: &Config) -> Vec<String> {
    let mut found: BTreeSet<(usize, String)> = BTreeSet::new();
    include_uses(file, "os-imports", &mut found);
    rust_source::each_level(file.syntax.to_token_stream(), &mut |tokens| {
        for i in 0..tokens.len() {
            if let Some(first) = rust_source::ident_text(tokens.get(i)) {
                let line = rust_source::line_of(&tokens[i]);
                let modules: Vec<&str> = config
                    .os_import_paths
                    .iter()
                    .filter(|(krate, _)| *krate == first)
                    .map(|(_, module)| module.as_str())
                    .collect();
                if !modules.is_empty() {
                    if rust_source::ident_text(tokens.get(i + 1)).as_deref() == Some("as") {
                        found.insert((
                            line,
                            format!(
                                "`{first} as ...` renames {first}, which hides its module paths"
                            ),
                        ));
                    }
                    if rust_source::is_path_separator(tokens, i + 1) {
                        match tokens.get(i + 3) {
                            Some(TokenTree::Ident(ident)) => {
                                let name = ident.to_string();
                                if modules.contains(&name.as_str()) {
                                    found.insert((line, format!("{first}::{name}")));
                                }
                            }
                            Some(TokenTree::Group(group))
                                if group.delimiter() == Delimiter::Brace =>
                            {
                                for (name, at) in use_group_heads(group.stream()) {
                                    if modules.contains(&name.as_str()) {
                                        found.insert((at, format!("{first}::{{{name}}}")));
                                    }
                                }
                            }
                            Some(TokenTree::Punct(p)) if p.as_char() == '*' => {
                                found.insert((
                                    line,
                                    format!(
                                        "{first}::* (a glob import brings {} into scope)",
                                        modules.join(", ")
                                    ),
                                ));
                            }
                            _ => {}
                        }
                    }
                }
                if first == "extern"
                    && let Some(TokenTree::Literal(literal)) = tokens.get(i + 1)
                    && let Some(abi) = rust_source::string_literal_value(literal)
                    && config.os_import_abis.contains(&abi)
                {
                    found.insert((line, format!("extern \"{abi}\"")));
                }
                processor_check_tokens(tokens, i, &first, line, &config.processor_checks, &mut found);
            }
            if let Some(TokenTree::Punct(pound)) = tokens.get(i)
                && pound.as_char() == '#'
            {
                let next = match tokens.get(i + 1) {
                    Some(TokenTree::Punct(bang)) if bang.as_char() == '!' => i + 2,
                    _ => i + 1,
                };
                if let Some(TokenTree::Group(group)) = tokens.get(next)
                    && group.delimiter() == Delimiter::Bracket
                {
                    for (name, at) in idents_anywhere(group.stream()) {
                        if config.os_import_attributes.contains(&name) {
                            found.insert((at, format!("#[{name}] attribute")));
                        }
                    }
                    for (name, at) in attribute_names(group.stream()) {
                        if config.processor_checks.attributes.contains(&name) {
                            found.insert((at, format!("#[{name}] attribute (a processor check)")));
                        }
                    }
                }
            }
        }
    });
    shown(file, found)
}

/// The processor checks at token `i`, whose identifier is `name`: a denied intrinsic or macro name
/// anywhere, and a denied instruction in the string literals of an `asm!` or `global_asm!`.
fn processor_check_tokens(
    tokens: &[TokenTree],
    i: usize,
    name: &str,
    line: usize,
    checks: &ProcessorChecks,
    found: &mut BTreeSet<(usize, String)>,
) {
    let bang = matches!(tokens.get(i + 1), Some(TokenTree::Punct(p)) if p.as_char() == '!');
    if checks.functions.iter().any(|function| function == name) {
        found.insert((line, format!("{name} (a processor check)")));
    }
    if checks.is_macro(name) {
        let shown = if bang { format!("{name}!") } else { name.to_owned() };
        found.insert((line, format!("{shown} (a processor check)")));
    }
    if bang
        && matches!(name, "asm" | "global_asm")
        && let Some(TokenTree::Group(group)) = tokens.get(i + 2)
    {
        for token in group.stream() {
            if let TokenTree::Literal(literal) = &token
                && let Some(text) = rust_source::string_literal_value(literal)
            {
                let lower = text.to_ascii_lowercase();
                let words: Vec<&str> = lower
                    .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                    .collect();
                for mnemonic in &checks.instructions {
                    if words.contains(&mnemonic.as_str()) {
                        found.insert((
                            rust_source::line_of(&token),
                            format!("{mnemonic} in {name}! (a processor check)"),
                        ));
                    }
                }
            }
        }
    }
}

/// The names of the attributes in one `#[...]` group with their lines: the first identifier, and,
/// for `cfg_attr(predicate, attr, ...)`, the names of the attributes after the predicate, at any
/// nesting. Words inside a `cfg(...)` predicate are not attribute names.
fn attribute_names(stream: TokenStream) -> Vec<(String, usize)> {
    let tokens: Vec<TokenTree> = stream.into_iter().collect();
    let Some(TokenTree::Ident(ident)) = tokens.first() else {
        return Vec::new();
    };
    let name = ident.to_string();
    let mut names = vec![(name.clone(), rust_source::line_of(&tokens[0]))];
    if name == "cfg_attr"
        && let Some(TokenTree::Group(args)) = tokens.get(1)
    {
        let mut element = Vec::new();
        let mut elements = Vec::new();
        for token in args.stream() {
            match &token {
                TokenTree::Punct(p) if p.as_char() == ',' => {
                    elements.push(std::mem::take(&mut element))
                }
                _ => element.push(token),
            }
        }
        elements.push(element);
        for attr in elements.into_iter().skip(1) {
            names.extend(attribute_names(attr.into_iter().collect()));
        }
    }
    names
}

/// The first identifier of each comma-separated element of a `use` group, with its line.
fn use_group_heads(stream: TokenStream) -> Vec<(String, usize)> {
    let mut heads = Vec::new();
    let mut at_start = true;
    for token in stream {
        match &token {
            TokenTree::Punct(p) if p.as_char() == ',' => at_start = true,
            TokenTree::Ident(ident) if at_start => {
                heads.push((ident.to_string(), rust_source::line_of(&token)));
                at_start = false;
            }
            _ => at_start = false,
        }
    }
    heads
}

/// Every identifier in `stream` at any depth, with its line.
fn idents_anywhere(stream: TokenStream) -> Vec<(String, usize)> {
    let mut found = Vec::new();
    rust_source::each_level(stream, &mut |tokens| {
        for token in tokens {
            if let TokenTree::Ident(ident) = token {
                found.push((ident.to_string(), rust_source::line_of(token)));
            }
        }
    });
    found
}

/// What `os-imports` covers, recorded in every receipt.
const OS_IMPORTS_SCOPE: &str = "the non-test code of the lib and bin targets of every portable package, as parsed, for denied std modules, ABIs and attributes, for processor checks (the denied intrinsic and is_*_feature_detected! names anywhere, #[target_feature] also inside cfg_attr while cfg(target_feature) stays allowed, and cpuid or xgetbv in the string literals of asm! and global_asm!) and for include! and include_str! (include_bytes!, and include_str! of a data file by its extension, read data and are allowed); build scripts run on the build host and are scanned only for those include macros; plain comments, tests/, benches/, examples/ and #[cfg(test)] items are outside the scan; OS-binding crates are denied as direct normal or build dependencies of a portable package on every resolved target and anywhere in its wasm32-unknown-unknown closure of normal dependencies excluding host proc-macro trees, while a transitive one on a native target (libc or rustix under a std-only crate) is allowed";

fn os_imports(
    ws: &Workspace,
    config: &Config,
    resolved: &ResolvedTargets,
    sources: &Sources,
    build_sources: &Sources,
) -> CheckResult {
    let mut findings = Vec::new();
    let (mut used, mut used_packages) = (BTreeSet::new(), BTreeSet::new());
    let mut files_scanned = Map::new();
    let mut build_files = 0;
    for member in ws.members.iter().filter(|member| member.is_portable()) {
        match sources.get(&member.name) {
            Some(Ok(files)) => {
                files_scanned.insert(member.name.clone(), json!(files.len()));
                for file in files {
                    findings.extend(without_exceptions(&file.rel, os_import_findings(file, config), config, &mut used));
                }
            }
            Some(Err(e)) => findings.push(format!("{}: {e}", member.name)),
            None => findings.push(format!("{}: no sources were read", member.name)),
        }
        match build_sources.get(&member.name) {
            Some(Ok(files)) => {
                build_files += files.len();
                for file in files {
                    findings.extend(include_findings(file, "os-imports"));
                }
            }
            Some(Err(e)) => findings.push(format!("{} build script: {e}", member.name)),
            None => {}
        }
    }
    let mut wasm_dependents = BTreeMap::new();
    for (target, result) in resolved {
        let Ok(graph) = result else {
            findings.push(format!(
                "[{target}] the resolved dependencies are not available"
            ));
            continue;
        };
        for member in ws.members.iter().filter(|member| member.is_portable()) {
            let direct = graph.reach(&member.id, normal_or_build, true);
            let closure = if target == WASM_TARGET {
                graph.reach(&member.id, normal_only, false)
            } else {
                BTreeSet::new()
            };
            for name in direct.union(&closure) {
                if !config.os_binding_crates.contains(name)
                    || config.package_exceptions.allow(&format!("[{target}] {}", member.name), name, &mut used_packages)
                {
                    continue;
                }
                if !direct.contains(name) {
                    let actual = wasm_dependents
                        .entry(name.clone())
                        .or_insert_with(|| graph.normal_dependents(ws, target, name));
                    match actual {
                        Ok(dependents) if !dependents.contains(&member.name) => continue,
                        Ok(_) => {}
                        Err(error) => {
                            findings.push(format!("[{target}] cannot establish {}'s normal dependency on {name}: {error}", member.name));
                            continue;
                        }
                    }
                }
                let relation = if direct.contains(name) {
                    format!("depends directly on the OS-binding crate {name}")
                } else {
                    format!(
                        "has the OS-binding crate {name} in its {WASM_TARGET} dependency closure"
                    )
                };
                findings.push(format!("[{target}] portable {} {relation}", member.name));
            }
        }
    }
    findings.extend(config.file_exceptions.unused(&used, |_| true));
    findings.extend(config.package_exceptions.unused(&used_packages, |name| config.os_binding_crates.contains(name)));
    let total: u64 = files_scanned.values().filter_map(Value::as_u64).sum();
    let summary = format!(
        "{total} non-test source files of {} portable packages against {} denied std modules, {} ABIs, {} attributes, {} processor checks and the include macros, plus {build_files} build-script files for the include macros; {} OS-binding crates as direct dependencies on {} and in the {WASM_TARGET} closure",
        files_scanned.len(),
        config.os_import_paths.len(),
        config.os_import_abis.len(),
        config.os_import_attributes.len(),
        config.processor_checks.len(),
        config.os_binding_crates.len(),
        target_names(resolved)
    );
    CheckResult::new(
        "os-imports",
        summary,
        findings,
        json!({
            "scope": OS_IMPORTS_SCOPE,
            "wasm_normal_dependency_source": "cargo tree --locked --workspace --all-features --target wasm32-unknown-unknown --edges normal,no-proc-macro --invert <resolved-package-id> --prefix none --format {p}",
            "files_scanned": files_scanned,
            "build_script_files_scanned": build_files,
            "targets": resolved.iter().map(|(target, _)| target.as_str()).collect::<Vec<_>>(),
        }),
    )
}

/// Whether `path` lies inside `dir`, comparing text with forward slashes, and case-insensitively
/// on Windows.
fn path_within(path: &Path, dir: &Path) -> bool {
    let normal = |p: &Path| {
        let text = p.to_string_lossy().replace('\\', "/");
        if cfg!(windows) {
            text.to_lowercase()
        } else {
            text
        }
    };
    let (path, dir) = (normal(path), normal(dir));
    path.strip_prefix(dir.trim_end_matches('/'))
        .is_some_and(|rest| rest.starts_with('/'))
}

/// The `compile_error!` refusal among cargo's JSON messages for one package: an error-level
/// compiler message of that package whose primary span lies in the package's own directory and
/// starts with `compile_error!`.
fn refusal_message(
    stdout: &str,
    root: &Path,
    package_id: &str,
    package_dir: &Path,
) -> Option<String> {
    for line in stdout.lines() {
        let Ok(message) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if message["reason"] != "compiler-message"
            || message["package_id"] != package_id
            || message["message"]["level"] != "error"
        {
            continue;
        }
        let refused = message["message"]["spans"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|span| span["is_primary"] == true)
            .any(|span| {
                let file = span["file_name"].as_str().map(|f| root.join(f));
                let first = span["text"][0]["text"].as_str().unwrap_or_default();
                file.is_some_and(|file| path_within(&file, package_dir))
                    && first.trim_start().starts_with("compile_error!")
            });
        if refused {
            return message["message"]["message"].as_str().map(str::to_owned);
        }
    }
    None
}

fn wasm_refusal(ws: &Workspace, log_dir: &Path) -> CheckResult {
    let mut findings = Vec::new();
    let mut details = Map::new();
    let _ = fs::create_dir_all(log_dir);
    let native: Vec<_> = ws.members.iter().filter(|m| m.is_native_only()).collect();
    for member in &native {
        // A cached successful build would answer for this run's compile, and cargo trusts file
        // modification times, so the package's wasm32 artifacts are removed first.
        let mut clean = Command::new(cargo::cargo_program());
        clean
            .args([
                "clean",
                "-p",
                &member.name,
                "--target",
                WASM_TARGET,
                "--locked",
            ])
            .current_dir(&ws.root);
        let mut command = Command::new(cargo::cargo_program());
        command
            .args([
                "check",
                "-p",
                &member.name,
                "--target",
                WASM_TARGET,
                "--locked",
            ])
            .arg("--message-format=json")
            .current_dir(&ws.root);
        let (clean_argv, argv) = (cargo::argv(&clean), cargo::argv(&command));
        let log = log_dir.join(format!("wasm-refusal-{}.log", member.name));
        let cleaned = match cargo::output(&mut clean) {
            Ok(out) if out.status.success() => Ok(out),
            Ok(out) => Err(format!(
                "{clean_argv:?} exited with {:?}: {}",
                out.status.code(),
                cargo::tail(&out.stderr, 10)
            )),
            Err(e) => Err(e),
        };
        let cleaned = match cleaned {
            Ok(out) => out,
            Err(e) => {
                findings.push(format!("{}: {e}", member.name));
                continue;
            }
        };
        let out = match cargo::output(&mut command) {
            Ok(out) => out,
            Err(e) => {
                findings.push(format!("{}: {e}", member.name));
                continue;
            }
        };
        let _ = fs::write(
            &log,
            format!(
                "{clean_argv:?}
exit code: {:?}
--- stderr
{}

{argv:?}
exit code: {:?}
--- stdout
{}
--- stderr
{}",
                cleaned.status.code(),
                cargo::text(&cleaned.stderr),
                out.status.code(),
                cargo::text(&out.stdout),
                cargo::text(&out.stderr)
            ),
        );
        let refusal = if out.status.success() {
            findings.push(format!(
                "{} compiled for {WASM_TARGET}; a native-only package must refuse it with compile_error!",
                member.name
            ));
            None
        } else {
            let refusal =
                refusal_message(&cargo::text(&out.stdout), &ws.root, &member.id, &member.dir);
            if refusal.is_none() {
                findings.push(format!(
                    "{} failed to compile for {WASM_TARGET} (exit code {:?}), but not through a compile_error! in its own sources; see {}",
                    member.name,
                    out.status.code(),
                    ws.rel(&log)
                ));
            }
            refusal
        };
        details.insert(
            member.name.clone(),
            json!({
                "clean_argv": clean_argv,
                "argv": argv,
                "exit_code": out.status.code(),
                "refusal": refusal,
                "log": ws.rel(&log),
            }),
        );
    }
    let names: Vec<&str> = native.iter().map(|m| m.name.as_str()).collect();
    let summary = format!(
        "{} native-only packages ({}) compiled afresh for {WASM_TARGET}; each must fail through its own compile_error!",
        names.len(),
        names.join(", ")
    );
    CheckResult::new("wasm-refusal", summary, findings, Value::Object(details))
}

#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    /// Native-only: tests a native program.
    #[test]
    fn one_repository_of_ours_from_two_commits_is_found() {
        let lock = |second: &str| format!(
            "source = \"git+https://github.com/DnaCalc/CalcVBA.git?rev=aa#aa\"\n\
             source = \"git+https://github.com/DnaCalc/CalcVBA?rev={second}#{second}\"\n\
             source = \"git+https://github.com/DnaCalc/CalcForms.git?rev=cc#cc\"\n"
        );
        assert!(repeated_revisions(&lock("aa")).is_empty());
        let found = repeated_revisions(&lock("bb"));
        assert_eq!(found.len(), 1);
        assert!(found[0].contains("CalcVBA from aa and bb"), "{found:?}");
    }

    fn real_config() -> Config {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("architecture.json");
        Config::parse(&fs::read_to_string(path).unwrap()).unwrap()
    }

    fn fixture_root(name: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests")
            .join("fixtures")
            .join(name)
    }

    fn fixture(name: &str) -> (PathBuf, Vec<SourceFile>) {
        let root = fixture_root(name);
        let files = rust_source::crate_sources(&root, &[root.join("src").join("lib.rs")]).unwrap();
        (root, files)
    }

    fn build_script(name: &str) -> Vec<SourceFile> {
        let root = fixture_root(name);
        rust_source::crate_sources(&root, &[root.join("build.rs")]).unwrap()
    }

    /// Check (b): every denied std module path, use-group member, glob, rename, ABI, attribute and
    /// include macro in non-test code is found with its line; test-only code, strings and doc
    /// comments are not. In a build script only the include macro is reported.
    #[test]
    fn os_imports_are_found_in_fixture_sources() {
        let config = real_config();
        let (_, files) = fixture("os_imports");
        let found: Vec<String> = files
            .iter()
            .flat_map(|file| os_import_findings(file, &config))
            .collect();
        let expected = [
            "src/lib.rs:10: std::fs",
            "src/lib.rs:12: std::{net}",
            "src/lib.rs:14: std::* (a glob import brings fs, process, os, net into scope)",
            "src/lib.rs:16: `std as ...` renames std, which hides its module paths",
            "src/lib.rs:19: std::process",
            "src/lib.rs:22: #[link] attribute",
            "src/lib.rs:23: extern \"system\"",
            "src/lib.rs:28: std::os",
            "src/lib.rs:41: __cpuid (a processor check)",
            "src/lib.rs:44: __cpuid_count (a processor check)",
            "src/lib.rs:44: _xgetbv (a processor check)",
            "src/lib.rs:47: is_x86_feature_detected! (a processor check)",
            "src/lib.rs:50: #[target_feature] attribute (a processor check)",
            "src/lib.rs:53: #[target_feature] attribute (a processor check)",
            "src/lib.rs:57: cpuid in asm! (a processor check)",
        ];
        assert_eq!(found, expected, "{found:#?}");
        let build: Vec<String> = build_script("os_imports")
            .iter()
            .flat_map(|file| include_findings(file, "os-imports"))
            .collect();
        assert_eq!(
            build,
            [
                "build.rs:6: include_str! reads a file that os-imports does not follow, so that file is unchecked"
            ],
            "{build:#?}"
        );
    }

    #[test]
    fn an_exception_allows_one_use_in_one_file_and_is_reported_when_unused() {
        let mut config = real_config();
        config.file_exceptions = Exceptions(BTreeSet::from(
            [("src/a.rs", "std::fs"), ("src/a.rs", "std::os")].map(|(file, what)| (file.to_owned(), what.to_owned())),
        ));
        let mut used = BTreeSet::new();
        let left = |file: &str, what: &str, used: &mut BTreeSet<_>| {
            without_exceptions(file, vec![format!("{file}:7: {what}")], &config, used).len()
        };
        assert_eq!(left("src/a.rs", "std::fs", &mut used), 0);
        assert_eq!(left("src/a.rs", "std::net", &mut used), 1);
        assert_eq!(left("src/b.rs", "std::fs", &mut used), 1);
        let unused = config.file_exceptions.unused(&used, |_| true);
        assert!(matches!(&unused[..], [one] if one.contains("src/a.rs for std::os")), "{unused:?}");
    }

    #[test]
    fn a_text_file_that_is_read_in_is_data() {
        let first = |text: &str| names_a_data_file(text.parse::<TokenStream>().unwrap().into_iter().next().as_ref());
        assert!(first("(\"../data/help.tsv\")") && first("(\"office.js\")"));
        assert!(!first("(\"kernel.s\")") && !first("(\"part.rs\")") && !first("(concat!(\"a\", \".txt\"))"));
    }

    /// PF.3 (dc-cnd41): the x87 backend is chosen when the crate is built, never by asking the
    /// processor. The CPUID reads in `soft87.rs` (module `hardware`) and `excel_numeric/mod.rs`
    /// are in `#[cfg(test)]` code, which decides whether a test compares against the processor,
    /// so the scan of the non-test code of `excel_numeric` and everything it declares finds none.
    ///
    /// `sure.rs` is left out: it chooses no backend, and asks only whether a fused multiplication can find the
    /// error of a product sooner. Its test `a_polynomial_is_the_one_of_stored_steps` has the same bits both ways.
    #[test]
    fn calc_func_x87_backends_ask_the_processor_only_in_tests() {
        let config = real_config();
        let workspace = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let dir = workspace.join("crates/calc-func/src/ported/excel_numeric");
        let soft87 = fs::read_to_string(dir.join("soft87.rs")).unwrap();
        assert!(soft87.contains("core::arch::x86_64::__cpuid(0)"));
        let files = rust_source::crate_sources(&workspace, &[dir.join("mod.rs")]).unwrap();
        assert!(files.iter().any(|file| file.rel.ends_with("excel_numeric/soft87.rs")));
        let sure = fs::read_to_string(dir.join("sure.rs")).unwrap();
        assert_eq!(sure.matches("is_x86_feature_detected!").count(), sure.matches("is_x86_feature_detected!(\"fma\")").count());
        let found: Vec<String> = files
            .iter()
            .filter(|file| !file.rel.ends_with("excel_numeric/sure.rs"))
            .flat_map(|file| os_import_findings(file, &config))
            .collect();
        assert_eq!(found, Vec::<String>::new());
    }

    /// The names of the packages in the tree, read from the folders that hold them.
    fn real_members() -> Vec<String> {
        let workspace = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut members = Vec::new();
        for folder in ["apps", "crates", "tools"] {
            for entry in fs::read_dir(workspace.join(folder)).unwrap() {
                let path = entry.unwrap().path();
                if path.join("Cargo.toml").is_file() {
                    members.push(path.file_name().unwrap().to_string_lossy().into_owned());
                }
            }
        }
        members.sort();
        members
    }

    /// U0.29 (dc-bvceo): every view crate in the tree is covered, and a new one is not until its rules are
    /// written: its own, a line in every other view's, and a line in each level-zero ceiling.
    #[test]
    fn dc_bvceo__every_view_crate_is_covered_and_a_new_one_is_found() {
        let config = real_config();
        let mut members = real_members();
        let views: Vec<&String> = members.iter().filter(|member| config.view_rules.is_view(member)).collect();
        assert_eq!(views.len(), 9, "{views:?}");
        assert_eq!(config.view_rules.coverage_findings(&config.rules, &members), Vec::<String>::new());

        members.push("dna-view-ledger".into());
        let found = config.view_rules.coverage_findings(&config.rules, &members);
        let mut expected: Vec<String> = [
            "dna-view-app", "dna-view-board", "dna-view-classic", "dna-view-custom", "dna-view-explorer", "dna-view-inspector",
            "dna-view-map", "dna-view-notebook", "dna-view-whatif",
        ]
        .map(|view| format!("the closure rule for {view} does not forbid dna-view-ledger"))
        .to_vec();
        expected.push(
            "dna-view-ledger is a view crate with no closure rule: add one that forbids the workbook host crates, dna-shell and every other view".into(),
        );
        expected.extend(
            ["dna-onecalc", "dna-formula-ui", "dna-onecalc-desktop"]
                .map(|package| format!("the closure rule for level-zero {package} does not forbid dna-view-ledger")),
        );
        assert_eq!(found, expected, "{found:#?}");

        // A rule that is there and lets the shell in is found too, and so is a ceiling that lets the grid in.
        let mut text: Value = serde_json::from_str(
            &fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("architecture.json")).unwrap(),
        )
        .unwrap();
        for rule in text["dependency_rules"].as_array_mut().unwrap() {
            let drop = match rule["package"].as_str() {
                Some("dna-view-notebook") => "dna-shell",
                Some("dna-formula-ui") => "dna-grid",
                _ => continue,
            };
            rule["forbidden"].as_array_mut().unwrap().retain(|name| name != drop);
        }
        let loose = Config::parse(&text.to_string()).unwrap();
        assert_eq!(loose.view_rules.coverage_findings(&loose.rules, &real_members()), [
            "the closure rule for dna-view-notebook does not forbid dna-shell",
            "the closure rule for level-zero dna-formula-ui does not forbid dna-grid",
        ]);
    }

    /// U0.29 (dc-bvceo): Classic's sources and manifest are one declaration, and each way of adding code to
    /// such a crate is reported with its line: a module, a helper, a type, a renderer, a macro that draws
    /// elements, a path into another crate, a host call, and an install that registers something else.
    #[test]
    fn dc_bvceo__a_composed_view_is_one_declaration() {
        let config = real_config();
        let [classic] = &config.view_rules.composed[..] else { panic!("one composed view") };
        assert_eq!(classic.package, "dna-view-classic");
        let workspace = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let root = workspace.join("apps/dna-view-classic");
        let files = rust_source::crate_sources(&workspace, &[root.join("src/lib.rs")]).unwrap();
        assert_eq!(files.len(), 1);
        let found: Vec<String> = files.iter().flat_map(|file| classic.source_findings(file)).collect();
        assert_eq!(found, Vec::<String>::new());

        // The manifest's own dependency table, as written.
        let manifest = fs::read_to_string(root.join("Cargo.toml")).unwrap();
        let table = manifest.split("[dependencies]").nth(1).expect("a dependency table");
        let direct: BTreeSet<String> = table
            .lines()
            .take_while(|line| !line.starts_with('['))
            .filter_map(|line| line.split_once('=').map(|(name, _)| name.trim().to_owned()))
            .collect();
        assert_eq!(classic.dependency_findings(&direct), Vec::<String>::new());
        assert!(!manifest.contains("[build-dependencies]") && !manifest.contains("[target."));
        let more = BTreeSet::from(["dna-kit".to_owned(), "dna-grid".to_owned(), "leptos".to_owned()]);
        assert_eq!(classic.dependency_findings(&more), [
            "dna-view-classic depends directly on dna-grid; a composed view depends on dna-kit alone",
            "dna-view-classic depends directly on leptos; a composed view depends on dna-kit alone",
        ]);
        assert_eq!(classic.dependency_findings(&BTreeSet::new()), [
            "dna-view-classic is allowed dna-kit and does not depend on it: take it off the list",
        ]);

        let (_, good) = fixture("composed_view_good");
        let found: Vec<String> = good.iter().flat_map(|file| classic.source_findings(file)).collect();
        assert_eq!(found, Vec::<String>::new());

        let (_, wrong) = fixture("composed_view");
        let found: Vec<String> = wrong.iter().flat_map(|file| classic.source_findings(file)).collect();
        let expected = [
            "src/lib.rs:5: leptos:: (a composed view names only dna_kit)",
            "src/lib.rs:7: a module (a composed view holds use items, constants and one install function)",
            "src/lib.rs:9: dna_grid:: (a composed view names only dna_kit)",
            "src/lib.rs:12: a function other than install (a composed view holds use items, constants and one install function)",
            "src/lib.rs:17: a type (a composed view holds use items, constants and one install function)",
            "src/lib.rs:19: an impl block (a composed view holds use items, constants and one install function)",
            "src/lib.rs:21: calc_skin:: (a composed view names only dna_kit)",
            "src/lib.rs:24: web_sys:: (a composed view names only dna_kit)",
            "src/lib.rs:25: view! (a composed view calls no macro)",
            "src/lib.rs:30: a static (a composed view holds use items, constants and one install function)",
            "src/lib.rs:30: calc_host:: (a composed view names only dna_kit)",
            "src/lib.rs:32: install does more than call compose on its registry once",
            "src/renderer.rs:3: a function other than install (a composed view holds use items, constants and one install function)",
        ];
        assert_eq!(found, expected, "{found:#?}");
    }

    #[test]
    fn the_real_configuration_parses_and_names_the_plan_rules() {
        let config = real_config();
        let rule = |package: &str| config.rules.iter().find(|r| r.package == package).unwrap();
        assert_eq!(
            rule("dna-onecalc").forbidden,
            [
                "calc-engine",
                "calc-host",
                "calc-skin-host",
                "dna-grid",
                "dna-view-classic",
                "dna-view-inspector",
                "dna-view-notebook",
                "dna-view-app",
                "dna-view-map",
                "dna-view-board",
                "dna-view-whatif",
                "dna-view-custom"
            ]
        );
        assert!(!rule("dna-onecalc").direct);
        let map = rule("dna-view-map");
        assert!(!map.direct);
        for package in ["calc-engine", "calc-host", "calc-skin-host", "dna-shell"] {
            assert!(map.forbidden.iter().any(|name| name == package));
        }
        assert_eq!(
            rule("calc-fml").forbidden,
            ["calc-engine", "calc-host", "calc-doc", "calc-vba"]
        );
        assert!(config.os_binding_crates.contains("windows-sys"));
    }
}
