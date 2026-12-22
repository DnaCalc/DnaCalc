//! The `views` check (UI plan U0.29): the public composition boundary.
//!
//! - Every workspace member whose name starts with the view prefix (`dna-view-`) has a closure rule that
//!   forbids the workbook host crates, the shell and every other view. A new view crate without one fails.
//! - The level-zero packages keep their ceiling: each has a closure rule that forbids every view but the
//!   level-zero ones, and the crates the ceiling names.
//! - A composed view (Classic) is one declaration: its direct dependencies are the ones allowed, and its
//!   sources hold only `use` items rooted in the allowed crates, constants, and one `install` function whose
//!   body is one `compose` call on its registry. No other item, no macro and no other path.

use super::{Rule, only_keys, string_list};
use crate::rust_source::{self, SourceFile};
use proc_macro2::{Delimiter, TokenStream, TokenTree};
use quote::ToTokens;
use serde_json::Value;
use std::collections::BTreeSet;
use syn::{Expr, FnArg, Item, Pat, Stmt, Visibility};

/// A view crate that holds no code of its own.
pub struct ComposedView {
    pub package: String,
    /// Its direct normal and build dependencies, all of them.
    pub dependencies: Vec<String>,
    /// The crates its paths may start with.
    pub imports: Vec<String>,
}

pub struct ViewRules {
    prefix: String,
    every_view_forbids: Vec<String>,
    level_zero_packages: Vec<String>,
    level_zero_views: Vec<String>,
    level_zero_forbids: Vec<String>,
    pub composed: Vec<ComposedView>,
}

impl ViewRules {
    pub fn parse(value: &Value) -> Result<ViewRules, String> {
        only_keys(value, &["prefix", "every_view_forbids", "level_zero", "composed"], "view_rules")?;
        let level_zero = &value["level_zero"];
        only_keys(level_zero, &["packages", "views", "forbids"], "view_rules.level_zero")?;
        let mut composed = Vec::new();
        for view in value["composed"].as_array().ok_or("view_rules.composed is not an array")? {
            only_keys(view, &["package", "dependencies", "imports"], "a composed view")?;
            composed.push(ComposedView {
                package: view["package"].as_str().ok_or("a composed view has no package")?.to_owned(),
                dependencies: string_list(&view["dependencies"], "a composed view's dependencies")?,
                imports: string_list(&view["imports"], "a composed view's imports")?,
            });
        }
        Ok(ViewRules {
            prefix: value["prefix"].as_str().filter(|prefix| !prefix.is_empty()).ok_or("view_rules has no prefix")?.to_owned(),
            every_view_forbids: string_list(&value["every_view_forbids"], "view_rules.every_view_forbids")?,
            level_zero_packages: string_list(&level_zero["packages"], "view_rules.level_zero.packages")?,
            level_zero_views: string_list(&level_zero["views"], "view_rules.level_zero.views")?,
            level_zero_forbids: string_list(&level_zero["forbids"], "view_rules.level_zero.forbids")?,
            composed,
        })
    }

    pub fn is_view(&self, package: &str) -> bool {
        package.starts_with(&self.prefix)
    }

    /// What the dependency rules leave uncovered, given the names of the workspace members. A closure rule
    /// covers a package; several rules for one package count together.
    pub fn coverage_findings(&self, rules: &[Rule], members: &[String]) -> Vec<String> {
        let views: Vec<&String> = members.iter().filter(|member| self.is_view(member)).collect();
        let forbidden = |package: &str| -> Option<BTreeSet<&str>> {
            let own: Vec<&Rule> = rules.iter().filter(|rule| rule.package == package && !rule.direct).collect();
            (!own.is_empty()).then(|| own.iter().flat_map(|rule| rule.forbidden.iter().map(String::as_str)).collect())
        };
        let mut findings = Vec::new();
        for view in &views {
            let Some(forbidden) = forbidden(view) else {
                findings.push(format!(
                    "{view} is a view crate with no closure rule: add one that forbids the workbook host crates, dna-shell and every other view"
                ));
                continue;
            };
            let siblings = views.iter().filter(|other| other != &view).map(|other| other.as_str());
            for name in self.every_view_forbids.iter().map(String::as_str).chain(siblings) {
                if !forbidden.contains(name) {
                    findings.push(format!("the closure rule for {view} does not forbid {name}"));
                }
            }
        }
        for package in &self.level_zero_packages {
            let Some(forbidden) = forbidden(package) else {
                findings.push(format!("level-zero {package} has no closure rule"));
                continue;
            };
            let above = views.iter().filter(|view| !self.level_zero_views.contains(view)).map(|view| view.as_str());
            for name in self.level_zero_forbids.iter().map(String::as_str).chain(above) {
                if !forbidden.contains(name) {
                    findings.push(format!("the closure rule for level-zero {package} does not forbid {name}"));
                }
            }
        }
        for view in self.level_zero_views.iter().chain(self.composed.iter().map(|composed| &composed.package)) {
            if !members.contains(view) {
                findings.push(format!("view_rules names {view}, which is not a workspace member"));
            }
        }
        findings
    }
}

impl ComposedView {
    /// The direct dependencies the declaration does not allow, and the allowed ones it no longer has.
    pub fn dependency_findings(&self, direct: &BTreeSet<String>) -> Vec<String> {
        let mut findings: Vec<String> = direct
            .iter()
            .filter(|name| !self.dependencies.contains(name))
            .map(|name| format!("{} depends directly on {name}; a composed view depends on {} alone", self.package, self.dependencies.join(", ")))
            .collect();
        findings.extend(
            self.dependencies.iter().filter(|name| !direct.contains(*name)).map(|name| {
                format!("{} is allowed {name} and does not depend on it: take it off the list", self.package)
            }),
        );
        findings
    }

    /// Everything in one source file that is not the declaration of a composed view.
    pub fn source_findings(&self, file: &SourceFile) -> Vec<String> {
        let mut found: BTreeSet<(usize, String)> = BTreeSet::new();
        let mut names: BTreeSet<String> = self.imports.iter().cloned().collect();
        names.extend(["Self", "self", "crate"].map(str::to_owned));
        let mut installs = 0;
        for item in &file.syntax.items {
            let line = first_line(item.to_token_stream());
            match item {
                Item::Use(item) => names.extend(leaves(item.tree.to_token_stream())),
                Item::Const(item) => {
                    names.insert(item.ident.to_string());
                }
                Item::Fn(item) if item.sig.ident == "install" => {
                    installs += 1;
                    if !matches!(item.vis, Visibility::Public(_)) {
                        found.insert((line, "install is not public".into()));
                    }
                    if !is_one_compose_call(item) {
                        found.insert((line, "install does more than call compose on its registry once".into()));
                    }
                }
                other => {
                    found.insert((line, format!("{} (a composed view holds use items, constants and one install function)", kind(other))));
                }
            }
        }
        if installs != 1 && file.rel.ends_with("src/lib.rs") {
            found.insert((1, format!("{installs} install functions; a composed view has one")));
        }
        rust_source::each_level(file.syntax.to_token_stream(), &mut |tokens| {
            for (i, token) in tokens.iter().enumerate() {
                let TokenTree::Ident(ident) = token else { continue };
                let name = ident.to_string();
                let bang = matches!(tokens.get(i + 1), Some(TokenTree::Punct(p)) if p.as_char() == '!');
                let called = matches!(tokens.get(i + 2), Some(TokenTree::Group(group)) if group.delimiter() != Delimiter::None);
                if bang && called {
                    found.insert((rust_source::line_of(token), format!("{name}! (a composed view calls no macro)")));
                }
                let head = rust_source::is_path_separator(tokens, i + 1) && (i < 2 || !rust_source::is_path_separator(tokens, i - 2));
                if head && !names.contains(&name) {
                    found.insert((rust_source::line_of(token), format!("{name}:: (a composed view names only {})", self.imports.join(", "))));
                }
            }
        });
        found.into_iter().map(|(line, what)| format!("{}:{line}: {what}", file.rel)).collect()
    }
}

fn first_line(stream: TokenStream) -> usize {
    stream.into_iter().next().map_or(1, |token| rust_source::line_of(&token))
}

fn kind(item: &Item) -> &'static str {
    match item {
        Item::Fn(_) => "a function other than install",
        Item::Impl(_) => "an impl block",
        Item::Struct(_) | Item::Enum(_) | Item::Union(_) | Item::Type(_) => "a type",
        Item::Trait(_) | Item::TraitAlias(_) => "a trait",
        Item::Mod(_) => "a module",
        Item::Static(_) => "a static",
        Item::Macro(_) => "a macro",
        Item::ExternCrate(_) | Item::ForeignMod(_) => "an extern item",
        _ => "an item",
    }
}

/// The names a `use` tree brings into scope: the last identifier of each path, or its rename.
fn leaves(tree: TokenStream) -> Vec<String> {
    let mut found = Vec::new();
    rust_source::each_level(tree, &mut |tokens| {
        for (i, token) in tokens.iter().enumerate() {
            let TokenTree::Ident(ident) = token else { continue };
            let last = !rust_source::is_path_separator(tokens, i + 1)
                && !matches!(tokens.get(i + 1), Some(TokenTree::Ident(next)) if next == "as");
            if last && ident != "as" {
                found.push(ident.to_string());
            }
        }
    });
    found
}

/// `fn install(registry: &mut Registry) { registry.compose(X); }` and nothing more.
fn is_one_compose_call(item: &syn::ItemFn) -> bool {
    let [FnArg::Typed(argument)] = item.sig.inputs.iter().collect::<Vec<_>>()[..] else { return false };
    let Pat::Ident(registry) = &*argument.pat else { return false };
    let [Stmt::Expr(Expr::MethodCall(call), _)] = &item.block.stmts[..] else { return false };
    let on_registry = matches!(&*call.receiver, Expr::Path(path) if path.path.is_ident(&registry.ident));
    let one_name = call.args.len() == 1 && matches!(&call.args[0], Expr::Path(_));
    on_registry && call.method == "compose" && one_name
}
