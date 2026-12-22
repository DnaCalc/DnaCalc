//! `cargo xtask contract-reference`: the reference of the view contract (UI_PLAN U0.01, dc-gu3wk).
//!
//! The reference is generated from the definitions: every struct and enum that can travel in a
//! `calc_skin::Envelope` or in a typed query's answer, read from the sources of calc-skin and the
//! crates whose types it re-exports. `--write` writes the index. `--check` fails when
//!
//! - a variant is in neither the frozen 1.0 baseline (`crates/calc-skin/data/contract-baseline.json`)
//!   nor `calc_skin::ADDED`, so no peer could know whether it may be sent;
//! - a field was added to a 1.0 struct or variant without a default, so an older peer's message
//!   would no longer decode;
//! - a 1.0 variant or field is gone, which needs a new major;
//! - an example no longer round-trips, or holds something its version does not have;
//! - the committed index differs from the generated one.
//!
//! `--doc` also builds the rustdoc of the contract crates. `--freeze` rewrites the baseline from
//! the sources: only for a new major, or to take in a 1.0 correction on purpose.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::path::Path;
use std::process::ExitCode;
use syn::visit::Visit;

pub const USAGE: &str = "usage: cargo xtask contract-reference [--check | --write | --freeze] [--doc]";

/// The crates whose definitions the contract is made of: calc-skin and what it re-exports.
const CRATES: &[&str] =
    &["crates/calc-skin", "crates/calc-session-types", "crates/calc-syntax", "crates/calc-macro-security", "crates/calc-value"];
/// The rustdoc packages `--doc` builds.
const DOC_PACKAGES: &[&str] = &["calc-skin", "calc-session-types"];
const BASELINE: &str = "crates/calc-skin/data/contract-baseline.json";
pub const INDEX: &str = "docs/generated/calc-skin-contract.md";
/// Where every message starts.
const ROOT: &str = "Envelope";

#[derive(Clone, Debug, PartialEq)]
struct Field {
    /// The name serde writes; a tuple position as `0`, `1`.
    name: String,
    ty: String,
    /// An older peer may leave it out: it has a serde default or is an `Option`.
    optional: bool,
    doc: String,
}

#[derive(Clone, Debug, PartialEq)]
struct Variant {
    name: String,
    doc: String,
    fields: Vec<Field>,
}

#[derive(Clone, Debug, PartialEq)]
enum Body {
    Enum(Vec<Variant>),
    Struct(Vec<Field>),
}

#[derive(Clone, Debug, PartialEq)]
struct Definition {
    name: String,
    file: String,
    doc: String,
    body: Body,
    /// Every identifier its field types name.
    refers: BTreeSet<String>,
}

#[derive(Clone, Debug, PartialEq)]
struct TypedQuery {
    name: String,
    answer: String,
    doc: String,
    refers: BTreeSet<String>,
}

/// The definitions that can travel, by name.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Model {
    types: BTreeMap<String, Definition>,
    queries: Vec<TypedQuery>,
    /// Names two travelling definitions share. Serde writes only the name, so neither can gain a variant that
    /// needs negotiating.
    clashes: Vec<String>,
}

fn serde_tokens(attrs: &[syn::Attribute]) -> Vec<String> {
    attrs
        .iter()
        .filter_map(|attr| match &attr.meta {
            syn::Meta::List(list) if list.path.is_ident("serde") => Some(list.tokens.to_string()),
            _ => None,
        })
        .collect()
}

/// The top-level, comma-separated parts of the serde attributes.
fn serde_parts(attrs: &[syn::Attribute]) -> Vec<String> {
    let mut parts = Vec::new();
    for tokens in serde_tokens(attrs) {
        let (mut depth, mut quoted, mut part) = (0_i32, false, String::new());
        for ch in tokens.chars() {
            match ch {
                '"' => quoted = !quoted,
                '(' | '[' | '{' if !quoted => depth += 1,
                ')' | ']' | '}' if !quoted => depth -= 1,
                ',' if !quoted && depth == 0 => {
                    parts.push(std::mem::take(&mut part));
                    continue;
                }
                _ => {}
            }
            part.push(ch);
        }
        parts.push(part);
    }
    parts.into_iter().map(|part| part.trim().to_owned()).filter(|part| !part.is_empty()).collect()
}

fn serde_value(parts: &[String], key: &str) -> Option<String> {
    parts.iter().find_map(|part| {
        let (name, value) = part.split_once('=')?;
        (name.trim() == key).then(|| value.trim().trim_matches('"').to_owned())
    })
}

fn has_flag(parts: &[String], key: &str) -> bool {
    parts.iter().any(|part| part == key || part.split_once('=').is_some_and(|(name, _)| name.trim() == key))
}

fn words(name: &str) -> Vec<String> {
    let mut words: Vec<String> = Vec::new();
    for part in name.split('_').filter(|part| !part.is_empty()) {
        for ch in part.chars() {
            if ch.is_uppercase() || words.is_empty() {
                words.push(String::new());
            }
            words.last_mut().expect("a word").extend(ch.to_lowercase());
        }
        words.push(String::new());
    }
    words.retain(|word| !word.is_empty());
    words
}

/// `name` as serde's `rename_all = rule` writes it.
fn renamed(name: &str, rule: Option<&str>) -> String {
    let words = words(name);
    let capital = |word: &String| {
        let mut chars = word.chars();
        chars.next().map(|first| first.to_uppercase().chain(chars).collect::<String>()).unwrap_or_default()
    };
    match rule {
        Some("kebab-case") => words.join("-"),
        Some("snake_case") => words.join("_"),
        Some("lowercase") => words.concat(),
        Some("UPPERCASE") => words.concat().to_uppercase(),
        Some("SCREAMING_SNAKE_CASE") => words.join("_").to_uppercase(),
        Some("PascalCase") => words.iter().map(capital).collect(),
        Some("camelCase") => {
            words.iter().enumerate().map(|(index, word)| if index == 0 { word.clone() } else { capital(word) }).collect()
        }
        _ => name.to_owned(),
    }
}

fn doc_of(attrs: &[syn::Attribute]) -> String {
    let lines: Vec<String> = attrs
        .iter()
        .filter_map(|attr| match &attr.meta {
            syn::Meta::NameValue(pair) if pair.path.is_ident("doc") => match &pair.value {
                syn::Expr::Lit(syn::ExprLit { lit: syn::Lit::Str(text), .. }) => Some(text.value().trim().to_owned()),
                _ => None,
            },
            _ => None,
        })
        .collect();
    lines.join(" ").trim().to_owned()
}

#[derive(Default)]
struct Idents(BTreeSet<String>);

impl<'ast> Visit<'ast> for Idents {
    fn visit_path_segment(&mut self, segment: &'ast syn::PathSegment) {
        self.0.insert(segment.ident.to_string());
        syn::visit::visit_path_segment(self, segment);
    }
}

fn type_text(ty: &syn::Type) -> String {
    let mut text = String::new();
    type_into(ty, &mut text);
    text
}

/// A type as a reader writes it: paths by their last segment.
fn type_into(ty: &syn::Type, out: &mut String) {
    match ty {
        syn::Type::Path(path) => {
            let Some(last) = path.path.segments.last() else { return };
            out.push_str(&last.ident.to_string());
            if let syn::PathArguments::AngleBracketed(arguments) = &last.arguments {
                out.push('<');
                let mut first = true;
                for argument in &arguments.args {
                    if !std::mem::take(&mut first) {
                        out.push_str(", ");
                    }
                    match argument {
                        syn::GenericArgument::Type(inner) => type_into(inner, out),
                        _ => out.push('_'),
                    }
                }
                out.push('>');
            }
        }
        syn::Type::Tuple(tuple) => {
            out.push('(');
            for (index, inner) in tuple.elems.iter().enumerate() {
                if index > 0 {
                    out.push_str(", ");
                }
                type_into(inner, out);
            }
            out.push(')');
        }
        syn::Type::Array(array) => {
            out.push('[');
            type_into(&array.elem, out);
            out.push_str("; _]");
        }
        syn::Type::Slice(slice) => {
            out.push('[');
            type_into(&slice.elem, out);
            out.push(']');
        }
        syn::Type::Reference(reference) => type_into(&reference.elem, out),
        syn::Type::Paren(inner) => type_into(&inner.elem, out),
        syn::Type::Group(inner) => type_into(&inner.elem, out),
        _ => out.push('_'),
    }
}

fn fields_of(fields: &syn::Fields, rule: Option<&str>, all_default: bool, refers: &mut BTreeSet<String>) -> Vec<Field> {
    fields
        .iter()
        .enumerate()
        .filter_map(|(index, field)| {
            let parts = serde_parts(&field.attrs);
            if parts.iter().any(|part| part == "skip") {
                return None;
            }
            let mut idents = Idents::default();
            idents.visit_type(&field.ty);
            let ty = type_text(&field.ty);
            let name = match &field.ident {
                Some(ident) => serde_value(&parts, "rename")
                    .unwrap_or_else(|| renamed(ident.to_string().trim_start_matches("r#"), rule)),
                None => index.to_string(),
            };
            let optional = all_default || has_flag(&parts, "default") || idents.0.contains("Option") && ty.starts_with("Option<");
            refers.extend(idents.0);
            Some(Field { name, ty, optional, doc: doc_of(&field.attrs) })
        })
        .collect()
}

fn definition(item: &syn::Item, file: &str) -> Option<Definition> {
    let mut refers = BTreeSet::new();
    let (ident, attrs, body) = match item {
        syn::Item::Struct(item) => {
            let parts = serde_parts(&item.attrs);
            let rule = serde_value(&parts, "rename_all");
            let fields = fields_of(&item.fields, rule.as_deref(), parts.iter().any(|part| part == "default"), &mut refers);
            (&item.ident, &item.attrs, Body::Struct(fields))
        }
        syn::Item::Enum(item) => {
            let parts = serde_parts(&item.attrs);
            let rule = serde_value(&parts, "rename_all");
            let variants = item
                .variants
                .iter()
                .filter(|variant| !serde_parts(&variant.attrs).iter().any(|part| part == "skip"))
                .map(|variant| {
                    let own = serde_parts(&variant.attrs);
                    Variant {
                        name: serde_value(&own, "rename")
                            .unwrap_or_else(|| renamed(&variant.ident.to_string(), rule.as_deref())),
                        doc: doc_of(&variant.attrs),
                        fields: fields_of(&variant.fields, serde_value(&own, "rename_all").as_deref(), false, &mut refers),
                    }
                })
                .collect();
            (&item.ident, &item.attrs, Body::Enum(variants))
        }
        _ => return None,
    };
    Some(Definition { name: ident.to_string(), file: file.to_owned(), doc: doc_of(attrs), body, refers })
}

/// One `query!(Name { fields } => Answer, build)` of calc-skin's typed queries.
fn typed_query(mac: &syn::ItemMacro) -> Option<TypedQuery> {
    use syn::parse::Parser;
    if !mac.mac.path.is_ident("query") {
        return None;
    }
    let parser = |input: syn::parse::ParseStream| -> syn::Result<TypedQuery> {
        let attrs = input.call(syn::Attribute::parse_outer)?;
        let name: syn::Ident = input.parse()?;
        let mut refers = Idents::default();
        if input.peek(syn::token::Brace) {
            let content;
            syn::braced!(content in input);
            while !content.is_empty() {
                let _: syn::Ident = content.parse()?;
                let _: syn::Token![:] = content.parse()?;
                let ty: syn::Type = content.parse()?;
                refers.visit_type(&ty);
                if !content.is_empty() {
                    let _: syn::Token![,] = content.parse()?;
                }
            }
        }
        let _: syn::Token![=>] = input.parse()?;
        let answer: syn::Type = input.parse()?;
        refers.visit_type(&answer);
        while !input.is_empty() {
            let _: proc_macro2::TokenTree = input.parse()?;
        }
        Ok(TypedQuery { name: name.to_string(), answer: type_text(&answer), doc: doc_of(&attrs), refers: refers.0 })
    };
    parser.parse2(mac.mac.tokens.clone()).ok()
}

fn collect(items: &[syn::Item], file: &str, found: &mut Vec<Definition>, queries: &mut Vec<TypedQuery>) {
    for item in items {
        match item {
            syn::Item::Mod(module) => {
                if let Some((_, inner)) = &module.content {
                    collect(inner, file, found, queries);
                }
            }
            syn::Item::Macro(mac) => queries.extend(typed_query(mac)),
            item => found.extend(definition(item, file)),
        }
    }
}

impl Model {
    /// The definitions reachable from an envelope and from the typed queries' answers, among `files`
    /// (path and parsed source, test-only items already removed).
    fn from_files(files: &[(String, syn::File)]) -> Self {
        let (mut found, mut queries) = (Vec::new(), Vec::new());
        for (file, syntax) in files {
            collect(&syntax.items, file, &mut found, &mut queries);
        }
        let mut by_name: BTreeMap<String, Vec<Definition>> = BTreeMap::new();
        for definition in found {
            by_name.entry(definition.name.clone()).or_default().push(definition);
        }
        let krate = |file: &str| file.split("/src/").next().unwrap_or(file).to_owned();
        // A name used in `file` means the definition in that file, else in that crate, else the first crate of
        // CRATES that has one: calc-skin, then what it re-exports.
        let resolve = |name: &str, file: &str| -> Option<&Definition> {
            let candidates = by_name.get(name)?;
            candidates
                .iter()
                .find(|candidate| candidate.file == file)
                .or_else(|| candidates.iter().find(|candidate| krate(&candidate.file) == krate(file)))
                .or_else(|| {
                    CRATES.iter().find_map(|known| candidates.iter().find(|candidate| krate(&candidate.file) == *known))
                })
                .or(candidates.first())
        };
        let query_file = "crates/calc-skin/src/query.rs";
        let mut pending: Vec<(String, String)> = vec![(ROOT.to_owned(), "crates/calc-skin/src/wire.rs".to_owned())];
        pending.extend(queries.iter().flat_map(|query| query.refers.iter().map(|name| (name.clone(), query_file.to_owned()))));
        let mut reached: BTreeMap<(String, String), Definition> = BTreeMap::new();
        while let Some((name, from)) = pending.pop() {
            let Some(definition) = resolve(&name, &from) else { continue };
            let key = (name, definition.file.clone());
            if reached.contains_key(&key) {
                continue;
            }
            pending.extend(definition.refers.iter().map(|refer| (refer.clone(), definition.file.clone())));
            reached.insert(key, definition.clone());
        }
        // Two travelling definitions of one name are told apart by their files.
        let mut count: BTreeMap<&str, usize> = BTreeMap::new();
        for (name, _) in reached.keys() {
            *count.entry(name).or_default() += 1;
        }
        let clashes: Vec<String> = count.iter().filter(|(_, count)| **count > 1).map(|(name, _)| (*name).to_owned()).collect();
        let types = reached
            .iter()
            .map(|((name, file), definition)| {
                let key = if count[name.as_str()] > 1 { format!("{name}@{file}") } else { name.clone() };
                (key, definition.clone())
            })
            .collect();
        queries.sort_by(|a, b| a.name.cmp(&b.name));
        Self { types, queries, clashes }
    }

    pub fn load(root: &Path) -> Result<Self, String> {
        let mut files = Vec::new();
        for krate in CRATES {
            let lib = root.join(krate).join("src").join("lib.rs");
            for file in crate::rust_source::crate_sources(root, &[lib])? {
                files.push((file.rel, file.syntax));
            }
        }
        Ok(Self::from_files(&files))
    }

    /// The baseline this model would freeze: each enum's variants with their fields, each struct's fields.
    fn baseline(&self) -> serde_json::Value {
        let names = |fields: &[Field]| fields.iter().map(|field| field.name.clone()).collect::<Vec<_>>();
        let (mut enums, mut structs) = (serde_json::Map::new(), serde_json::Map::new());
        for (name, definition) in &self.types {
            match &definition.body {
                Body::Enum(variants) => {
                    let variants: serde_json::Map<_, _> =
                        variants.iter().map(|variant| (variant.name.clone(), names(&variant.fields).into())).collect();
                    enums.insert(name.clone(), variants.into());
                }
                Body::Struct(fields) => {
                    structs.insert(name.clone(), names(fields).into());
                }
            }
        }
        serde_json::json!({ "major": 1, "minor": 0, "enums": enums, "structs": structs })
    }
}

fn strings(value: Option<&serde_json::Value>) -> BTreeSet<String> {
    value
        .and_then(serde_json::Value::as_array)
        .map(|items| items.iter().filter_map(|item| item.as_str().map(str::to_owned)).collect())
        .unwrap_or_default()
}

/// What stops `model` from being the contract `baseline` and `added` describe, one finding per line.
fn findings(model: &Model, baseline: &serde_json::Value, added: &[calc_skin::Added]) -> Vec<String> {
    let mut out = Vec::new();
    let new_field = |owner: &str, known: &BTreeSet<String>, fields: &[Field], out: &mut Vec<String>| {
        for field in fields.iter().filter(|field| !known.contains(&field.name) && !field.optional) {
            out.push(format!(
                "{owner} gained the field `{}` without a default: an older peer's message would not decode. \
                 Give it #[serde(default)] or make it an Option",
                field.name
            ));
        }
        for gone in known.iter().filter(|name| !fields.iter().any(|field| &field.name == *name)) {
            out.push(format!("{owner} lost its 1.0 field `{gone}`: that needs a new major"));
        }
    };
    for entry in added.iter().filter(|entry| model.clashes.iter().any(|clash| clash == entry.family)) {
        out.push(format!(
            "calc_skin::ADDED lists {}::{}, but two travelling enums are named {}: rename one first, since a peer \
             is told only the name",
            entry.family, entry.variant, entry.family
        ));
    }
    let enums = baseline.get("enums").and_then(serde_json::Value::as_object);
    let structs = baseline.get("structs").and_then(serde_json::Value::as_object);
    for (name, definition) in &model.types {
        match &definition.body {
            Body::Enum(variants) => {
                let frozen = enums.and_then(|enums| enums.get(name)).and_then(serde_json::Value::as_object);
                for variant in variants {
                    // An entry for the whole enum (`*`) lists a variant only of an enum that is itself new.
                    let listed = calc_skin::added_entry(added, &definition.name, &variant.name)
                        .is_some_and(|entry| entry.variant != "*" || frozen.is_none());
                    match frozen.and_then(|frozen| frozen.get(&variant.name)) {
                        Some(_) if listed => out.push(format!(
                            "{name}::{} is in the 1.0 baseline and in calc_skin::ADDED: it can be only one",
                            variant.name
                        )),
                        Some(fields) => new_field(&format!("{name}::{}", variant.name), &strings(Some(fields)), &variant.fields, &mut out),
                        None if listed => {}
                        None => out.push(format!(
                            "{name}::{} is missing from the contract index: list it in calc_skin::ADDED \
                             (crates/calc-skin/src/contract.rs) with the minor that introduces it and its feature",
                            variant.name
                        )),
                    }
                }
                for gone in frozen.into_iter().flat_map(|frozen| frozen.keys()) {
                    if !variants.iter().any(|variant| &variant.name == gone) {
                        out.push(format!("{name}::{gone} is in the 1.0 baseline but not in the sources: removing it needs a new major"));
                    }
                }
            }
            Body::Struct(fields) => {
                if let Some(frozen) = structs.and_then(|structs| structs.get(name)) {
                    new_field(name, &strings(Some(frozen)), fields, &mut out);
                }
            }
        }
    }
    for (kind, frozen) in [("enum", enums), ("struct", structs)] {
        for gone in frozen.into_iter().flat_map(|frozen| frozen.keys()).filter(|name| !model.types.contains_key(*name)) {
            out.push(format!("the 1.0 {kind} {gone} no longer travels: removing it needs a new major"));
        }
    }
    for entry in added {
        let known = model.types.values().any(|definition| match &definition.body {
            Body::Enum(variants) => {
                definition.name == entry.family
                    && (entry.variant == "*" || variants.iter().any(|variant| variant.name == entry.variant))
            }
            Body::Struct(_) => false,
        });
        if !known {
            out.push(format!("calc_skin::ADDED lists {}::{}, which the sources do not define", entry.family, entry.variant));
        }
        if entry.variant == "*" && enums.is_some_and(|enums| enums.contains_key(entry.family)) {
            out.push(format!(
                "calc_skin::ADDED lists every variant of {}, which is a 1.0 enum: list each added variant by name",
                entry.family
            ));
        }
        if entry.feature.is_some_and(|feature| !calc_skin::FEATURES.iter().any(|known| known.name == feature)) {
            out.push(format!("{}::{} names a feature calc_skin::FEATURES does not list", entry.family, entry.variant));
        }
    }
    out
}

/// What is wrong with the versioned examples: each must cross the wire unchanged and hold only what its
/// version has.
fn example_findings(added: &[calc_skin::Added]) -> Vec<String> {
    let mut out = Vec::new();
    for example in calc_skin::contract_examples() {
        let text = serde_json::to_string(&example.envelope).expect("an envelope encodes");
        match calc_skin::decode(text.as_bytes(), None) {
            Ok(packet) if packet.envelope == example.envelope => {}
            Ok(_) => out.push(format!("example `{}` does not decode to what was encoded", example.name)),
            Err(reason) => out.push(format!("example `{}` does not decode: {reason:?}", example.name)),
        }
        let agreed = calc_skin::Agreement {
            major: calc_skin::CONTRACT_MAJOR,
            minor: example.minor,
            features: example.features.iter().map(|name| (*name).to_owned()).collect(),
        };
        if let Err(reason) = agreed.admits_with(added, &example.envelope) {
            out.push(format!("example `{}` holds what {}.{} does not have: {reason:?}", example.name, agreed.major, example.minor));
        }
    }
    out
}

fn first_sentence(doc: &str) -> String {
    let end = doc.find(". ").map_or(doc.len(), |at| at + 1);
    doc[..end].replace('|', "\\|")
}

fn field_list(fields: &[Field]) -> String {
    if fields.is_empty() {
        return String::new();
    }
    let named = fields.iter().any(|field| field.name.parse::<usize>().is_err());
    let parts: Vec<String> = fields
        .iter()
        .map(|field| {
            let ty = field.ty.replace('|', "\\|");
            let optional = if field.optional { "?" } else { "" };
            if named { format!("`{}{optional}: {ty}`", field.name) } else { format!("`{ty}`") }
        })
        .collect();
    parts.join(", ")
}

fn since(family: &str, variant: &str, added: &[calc_skin::Added]) -> (String, String) {
    match calc_skin::added_entry(added, family, variant) {
        Some(entry) => (format!("1.{}", entry.minor), entry.feature.unwrap_or("").to_owned()),
        None => ("1.0".into(), String::new()),
    }
}

fn enum_table(out: &mut String, model: &Model, name: &str, added: &[calc_skin::Added]) {
    let Some(Definition { name: family, doc, body: Body::Enum(variants), file, .. }) = model.types.get(name) else { return };
    let _ = writeln!(out, "### {name}\n");
    if !doc.is_empty() {
        let _ = writeln!(out, "{doc}\n");
    }
    let _ = writeln!(out, "Defined in `{file}`.\n");
    let _ = writeln!(out, "| Variant | Carries | Since | Feature | What |\n|---|---|---|---|---|");
    for variant in variants {
        let (version, feature) = since(family, &variant.name, added);
        let _ = writeln!(
            out,
            "| `{}` | {} | {version} | {feature} | {} |",
            variant.name,
            field_list(&variant.fields),
            first_sentence(&variant.doc)
        );
    }
    out.push('\n');
}

/// The index, as Markdown.
fn render(model: &Model, added: &[calc_skin::Added]) -> String {
    let mut out = String::new();
    let features = calc_skin::FEATURES;
    let _ = writeln!(
        out,
        "# calc-skin contract reference\n\n\
         Generated by `cargo xtask contract-reference --write` from the definitions in {}. Do not edit it by hand: \
         `cargo xtask contract-reference --check` fails when it differs from the sources.\n\n\
         Contract version **{}.{}**. Envelope framing `schema` **{}**. {} enums and {} structs travel.\n",
        CRATES.iter().map(|krate| format!("`{krate}`")).collect::<Vec<_>>().join(", "),
        calc_skin::CONTRACT_MAJOR,
        calc_skin::CONTRACT_MINOR,
        calc_skin::SCHEMA_VERSION,
        model.types.values().filter(|definition| matches!(definition.body, Body::Enum(_))).count(),
        model.types.values().filter(|definition| matches!(definition.body, Body::Struct(_))).count(),
    );
    out.push_str(
        "## How two sides agree\n\n\
         1. Every control message is an `Envelope { schema, request, message }`, as JSON, beside an optional binary \
         payload. A receiver refuses another `schema` with `Refusal::SchemaMismatch` before it reads the message.\n\
         2. The first request on a connection is `WorkbookRequest::Hello { major, minor, features }`. The host answers \
         `WorkbookReply::Welcome` with the same major, the lesser minor and the features both sides listed that the agreed minor has, then the \
         connection's capabilities, the host runtime's incarnation and the window the connection shows.\n\
         3. A different major is `Refusal::ContractMismatch`. Any other request before a Welcome is \
         `Refusal::HelloRequired`. Neither reaches the workbook, and the host publishes nothing to that client.\n\
         4. A variant marked with a later version or a feature below is sent only on a connection that negotiated \
         it; otherwise the sender refuses it with `Refusal::NotNegotiated`.\n\
         5. A field marked `?` may be left out. Both sides ignore fields they do not know.\n\
         6. Variants inside a typed query's answer travel as opaque JSON, so the host that builds the answer checks \
         them against the agreement itself.\n\n\
         The rustdoc of the same definitions is built by `cargo xtask contract-reference --doc`.\n\n",
    );
    out.push_str("## Features\n\n");
    if features.is_empty() {
        out.push_str("None yet: everything in 1.0 is spoken by every 1.x peer.\n\n");
    } else {
        out.push_str("| Feature | Since | What |\n|---|---|---|\n");
        for feature in features {
            let _ = writeln!(out, "| `{}` | 1.{} | {} |", feature.name, feature.minor, feature.summary);
        }
        out.push('\n');
    }
    let sections: &[(&str, &[&str])] = &[
        ("Messages", &["Message"]),
        ("Requests", &["WorkbookRequest"]),
        ("Replies", &["WorkbookReply"]),
        ("Events and updates", &["Event", "Update"]),
        ("Queries", &["WorkbookQuery"]),
        ("Operations", &["Operation"]),
        ("Refusals", &["Refusal"]),
        ("Capabilities", &["Capability"]),
        ("Formula requests", &["FormulaQuery", "FormulaOperation", "FormulaAnswer"]),
    ];
    let mut shown = BTreeSet::new();
    for (title, names) in sections {
        let _ = writeln!(out, "## {title}\n");
        for name in *names {
            enum_table(&mut out, model, name, added);
            shown.insert((*name).to_owned());
        }
        if *title == "Queries" {
            out.push_str("### Typed queries\n\nEach typed query builds one `WorkbookQuery` and names the type of its answer's body.\n\n");
            out.push_str("| Query | Answer | What |\n|---|---|---|\n");
            for query in &model.queries {
                let _ = writeln!(out, "| `{}` | `{}` | {} |", query.name, query.answer.replace('|', "\\|"), first_sentence(&query.doc));
            }
            out.push('\n');
        }
    }
    if !model.clashes.is_empty() {
        let _ = writeln!(
            out,
            "## Shared names\n\nTwo travelling definitions each are named {}. They are listed below as `Name@file`. \
             A peer is told only the name, so neither of a pair can gain a variant that needs negotiating.\n",
            model.clashes.iter().map(|name| format!("`{name}`")).collect::<Vec<_>>().join(", ")
        );
    }
    out.push_str("## Other enums\n\n");
    for (name, definition) in &model.types {
        if matches!(definition.body, Body::Enum(_)) && !shown.contains(name) {
            enum_table(&mut out, model, name, added);
        }
    }
    out.push_str("## Structs\n\n| Struct | Fields | Defined in |\n|---|---|---|\n");
    for (name, definition) in &model.types {
        if let Body::Struct(fields) = &definition.body {
            let _ = writeln!(out, "| `{name}` | {} | `{}` |", field_list(fields), definition.file);
        }
    }
    out.push_str("\n## Examples\n\nEach example is built from the typed definitions and checked to cross the wire unchanged.\n\n");
    for example in calc_skin::contract_examples() {
        let needs = if example.features.is_empty() { String::new() } else { format!(", with {}", example.features.join(", ")) };
        let _ = writeln!(
            out,
            "### {}\n\n{} Since 1.{}{needs}.\n\n```json\n{}\n```\n",
            example.name,
            example.note,
            example.minor,
            serde_json::to_string_pretty(&example.envelope).expect("an envelope encodes")
        );
    }
    out
}

fn read_baseline(root: &Path) -> Result<serde_json::Value, String> {
    let path = root.join(BASELINE);
    let text = fs::read_to_string(&path).map_err(|error| format!("cannot read {BASELINE}: {error}"))?;
    serde_json::from_str(&text).map_err(|error| format!("{BASELINE} is not JSON: {error}"))
}

/// Everything `--check` verifies, as findings. Empty when the reference is current.
pub fn check(root: &Path) -> Result<Vec<String>, String> {
    let model = Model::load(root)?;
    let baseline = read_baseline(root)?;
    // The copy compiled into calc-skin is the one a running host would describe itself by.
    let compiled: serde_json::Value =
        serde_json::from_str(calc_skin::BASELINE).map_err(|error| format!("calc_skin::BASELINE is not JSON: {error}"))?;
    let mut out = findings(&model, &baseline, calc_skin::ADDED);
    if compiled != baseline {
        out.push(format!("calc_skin::BASELINE is not {BASELINE}: rebuild"));
    }
    out.extend(example_findings(calc_skin::ADDED));
    let rendered = render(&model, calc_skin::ADDED);
    let committed = fs::read_to_string(root.join(INDEX)).unwrap_or_default();
    if committed.replace("\r\n", "\n") != rendered {
        out.push(format!("{INDEX} differs from the definitions: run `cargo xtask contract-reference --write`"));
    }
    Ok(out)
}

pub fn run(raw: &[String]) -> ExitCode {
    let known = ["--check", "--write", "--freeze", "--doc"];
    let modes = raw.iter().filter(|arg| ["--check", "--write", "--freeze"].contains(&arg.as_str())).count();
    if raw.iter().any(|arg| !known.contains(&arg.as_str())) || modes > 1 {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    }
    let has = |flag: &str| raw.iter().any(|arg| arg == flag);
    let result = (|| -> Result<bool, String> {
        let cwd = std::env::current_dir().map_err(|error| error.to_string())?;
        let workspace = crate::cargo::Workspace::load(&cwd)?;
        let root = &workspace.root;
        if has("--freeze") {
            let model = Model::load(root)?;
            let text = serde_json::to_string_pretty(&model.baseline()).expect("a baseline encodes");
            fs::write(root.join(BASELINE), text + "\n").map_err(|error| format!("cannot write {BASELINE}: {error}"))?;
            println!("xtask contract-reference: froze {} types into {BASELINE}; rebuild, then --write", model.types.len());
        } else if has("--write") {
            let model = Model::load(root)?;
            let problems = findings(&model, &read_baseline(root)?, calc_skin::ADDED);
            if !problems.is_empty() {
                problems.iter().for_each(|problem| eprintln!("xtask contract-reference: {problem}"));
                return Ok(false);
            }
            let path = root.join(INDEX);
            fs::write(&path, render(&model, calc_skin::ADDED)).map_err(|error| format!("cannot write {INDEX}: {error}"))?;
            println!("xtask contract-reference: wrote {INDEX} ({} types, {} typed queries)", model.types.len(), model.queries.len());
        } else {
            let problems = check(root)?;
            problems.iter().for_each(|problem| eprintln!("xtask contract-reference: {problem}"));
            if !problems.is_empty() {
                return Ok(false);
            }
            println!("xtask contract-reference: {INDEX} matches the definitions");
        }
        if has("--doc") {
            let mut command = std::process::Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()));
            command.current_dir(root).args(["doc", "--no-deps"]);
            for package in DOC_PACKAGES {
                command.args(["-p", package]);
            }
            let status = command.status().map_err(|error| format!("cannot run cargo doc: {error}"))?;
            if !status.success() {
                return Ok(false);
            }
            println!("xtask contract-reference: rustdoc at target/doc/calc_skin/index.html");
        }
        Ok(true)
    })();
    match result {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        Err(error) => {
            eprintln!("xtask contract-reference: {error}");
            ExitCode::from(1)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const V1: &str = r#"
        pub struct Envelope { pub schema: u32, pub message: Message }
        pub enum Message { Request(Request), Failure(Refusal) }
        /// What a client asks.
        pub enum Request {
            /// Start.
            Hello { major: u32 },
            Ask { query: Query, budget: Budget },
        }
        #[serde(rename_all = "kebab-case")]
        pub enum Query { Summary, CellFormat }
        pub struct Budget { pub cells: u64 }
        pub enum Refusal { ReadOnly }
        pub struct NotSent { pub x: u8 }
        query!(
            /// The book.
            SummaryOf { depth: Depth } => Vec<Answered>, |_| Query::Summary
        );
        pub struct Answered { pub name: String }
        pub enum Depth { Shallow }
    "#;

    fn model(source: &str) -> Model {
        Model::from_files(&[("crates/calc-skin/src/lib.rs".into(), syn::parse_file(source).unwrap())])
    }

    fn problems(source: &str, added: &[calc_skin::Added]) -> Vec<String> {
        findings(&model(source), &model(V1).baseline(), added)
    }

    #[test]
    fn the_model_holds_what_an_envelope_and_the_typed_answers_reach() {
        let model = model(V1);
        let names: Vec<_> = model.types.keys().map(String::as_str).collect();
        assert_eq!(names, ["Answered", "Budget", "Depth", "Envelope", "Message", "Query", "Refusal", "Request"]);
        assert_eq!(model.queries.len(), 1);
        assert_eq!((model.queries[0].name.as_str(), model.queries[0].answer.as_str()), ("SummaryOf", "Vec<Answered>"));
        assert_eq!(model.baseline()["enums"]["Query"], serde_json::json!({ "summary": [], "cell-format": [] }));
        assert_eq!(model.baseline()["enums"]["Request"]["Ask"], serde_json::json!(["query", "budget"]));
        assert!(problems(V1, &[]).is_empty());
        let index = render(&model, &[]);
        assert!(index.contains("| `Hello` | `major: u32` | 1.0 |  | Start. |"), "{index}");
        assert!(index.contains("| `SummaryOf` | `Vec<Answered>` | The book. |"), "{index}");
    }

    #[test]
    fn a_variant_missing_from_the_index_fails_until_it_is_listed() {
        let later = V1.replace("Ask { query: Query, budget: Budget },", "Ask { query: Query, budget: Budget }, Surface(u8),");
        let found = problems(&later, &[]);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].starts_with("Request::Surface is missing from the contract index"), "{found:?}");

        let listed = [calc_skin::Added { family: "Request", variant: "Surface", minor: 1, feature: None }];
        assert!(problems(&later, &listed).is_empty());
        let index = render(&model(&later), &listed);
        assert!(index.contains("| `Surface` | `u8` | 1.1 |"), "{index}");

        // A renamed variant is listed by the name serde writes.
        let renamed = V1.replace("Summary, CellFormat", "Summary, CellFormat, EditRights");
        assert!(problems(&renamed, &[])[0].starts_with("Query::edit-rights is missing"));
    }

    #[test]
    fn an_added_field_needs_a_default_and_nothing_from_one_point_nought_may_go() {
        let required = V1.replace("pub cells: u64", "pub cells: u64, pub nodes: u64");
        assert!(problems(&required, &[])[0].starts_with("Budget gained the field `nodes` without a default"));
        for optional in ["#[serde(default)] pub nodes: u64", "pub nodes: Option<u64>", "#[serde(default, skip_serializing_if = \"is_zero\")] pub nodes: u64"] {
            let source = V1.replace("pub cells: u64", &format!("pub cells: u64, {optional}"));
            assert!(problems(&source, &[]).is_empty(), "{optional}");
        }
        let in_variant = V1.replace("Hello { major: u32 }", "Hello { major: u32, minor: u32 }");
        assert!(problems(&in_variant, &[])[0].starts_with("Request::Hello gained the field `minor`"));

        let dropped = V1.replace("Hello { major: u32 },", "");
        assert!(problems(&dropped, &[])[0].contains("Request::Hello is in the 1.0 baseline but not in the sources"));
        let narrowed = V1.replace("Ask { query: Query, budget: Budget }", "Ask { query: Query }");
        assert!(problems(&narrowed, &[]).iter().any(|found| found.contains("Request::Ask lost its 1.0 field `budget`")));

        // A new enum is listed once, and a 1.0 enum never as a whole.
        let new_enum = V1.replace("pub struct Budget { pub cells: u64 }", "pub struct Budget { pub cells: u64, pub mode: Option<Mode> }\npub enum Mode { Fast, Slow }");
        assert_eq!(problems(&new_enum, &[]).len(), 2);
        let whole = [calc_skin::Added { family: "Mode", variant: "*", minor: 1, feature: None }];
        assert!(problems(&new_enum, &whole).is_empty());
        let later = V1.replace("Summary, CellFormat", "Summary, CellFormat, Rights");
        let whole = [calc_skin::Added { family: "Query", variant: "*", minor: 1, feature: None }];
        assert!(problems(&later, &whole).iter().any(|found| found.contains("which is a 1.0 enum")));

        let stale = [calc_skin::Added { family: "Request", variant: "Gone", minor: 1, feature: None }];
        assert!(problems(V1, &stale)[0].contains("which the sources do not define"));
        let twice = [calc_skin::Added { family: "Request", variant: "Hello", minor: 1, feature: None }];
        assert!(problems(V1, &twice)[0].contains("it can be only one"));
    }

    /// Native-only: reads the workspace's sources and the committed reference.
    #[test]
    fn the_committed_reference_matches_the_definitions() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let found = check(&root).unwrap();
        assert!(found.is_empty(), "{}", found.join("\n"));
    }
}
