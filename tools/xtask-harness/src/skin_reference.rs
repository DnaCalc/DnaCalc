//! `cargo xtask skin-reference`: the published catalogue and the four document schemas (UI_PLAN U0.28,
//! dc-ceqxn).
//!
//! Two things are generated, and `--check` fails when either differs from what is committed:
//!
//! - **Schemas.** One JSON Schema (draft 2020-12) for each of `dna.view/1`, `dna.arrangement/1`, `dna.skin/1`
//!   and `dna.page/1`, read from the definitions in `crates/calc-skin/src/declarations.rs` and the types they
//!   name. A member, a variant or an alias added to a definition changes the schema, so a schema that was not
//!   written again fails the check. A schema says what the reader accepts as a shape. What needs the
//!   installation or the workbook to decide is listed in each schema under `x-dna-semantic`.
//! - **Catalogue.** `docs/guide/skinning/catalogue.json`: every installed block, command and panel from
//!   `apps/dnacalc/data/installation.json` (which a dna-shell test writes from a running window), the key
//!   layers in the order they win, a minimal document for each region, and the refusals a set of broken
//!   documents gets. `docs/generated/skin-catalogue.md` is the same for reading.
//!
//! The check also reads every shipped example with both the schema and the runtime
//! (`dna_skin_runtime::skin::faults_in`), and each broken document must be refused at the path it names.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::path::Path;
use std::process::ExitCode;

use serde_json::{Map, Value, json};

pub const USAGE: &str = "usage: cargo xtask skin-reference [--check | --write]";

/// The crates the declarations are read from, nearest first.
/// The runtime comes last: it holds the deployment document, and a name it shares with the contract is the
/// contract's.
const CRATES: &[&str] = &["crates/calc-skin", "crates/calc-session-types", "crates/calc-syntax", "apps/dna-skin-runtime"];
const INSTALLATION: &str = "apps/dnacalc/data/installation.json";
/// What each command does on screen, one line by command id, written by whoever read the command's handler. An
/// installed command without a line stops the check, and so does a line for a command that is not installed.
const NOTES: &str = "apps/dnacalc/data/command-notes.json";
pub const GUIDE: &str = "docs/guide/skinning";
pub const CATALOGUE: &str = "docs/guide/skinning/catalogue.json";
pub const INDEX: &str = "docs/generated/skin-catalogue.md";
const EXAMPLES: &str = "docs/guide/skinning/examples";
const REFUSED: &str = "docs/guide/skinning/examples/refused.json";
/// The catalogue's own version. A change a reader of the file could trip over raises it.
const CATALOGUE_SCHEMA: &str = "dna.catalogue/1";

/// A published document kind: its name, the definition it is read as and what only the runtime can decide.
pub struct Kind {
    pub name: &'static str,
    root: &'static str,
    pub file: &'static str,
    semantic: &'static [&'static str],
}

const BOUND: &str = "bind: the anchor and the address of each binding name the same source in the workbook. This \
                     needs the workbook: `dnacalc skin validate <file> --workbook <book>`.";
const PARTS: &str = "Page parts: IDs are unique in the page, each component is an installed block that may sit in \
                     a page, its props fit the block's props schema, and its bindings are the block's slots, \
                     with every required slot bound to a source address that is not empty.";
const THEME: &str = "theme: base and density are known names, each override is an sRGB hex colour on a token \
                     that may be changed, and the resulting colours keep their contrast.";
const KEYS: &str = "keymap: the profile is known, each chord and condition parses, no chord is one of the safety \
                    keys, and no two bindings overlap.";

pub const KINDS: &[Kind] = &[
    Kind {
        name: "dna.view/1",
        root: "ViewManifest",
        file: "dna.view-1.schema.json",
        semantic: &[
            "Size: at most 1 MiB, 64 levels deep, 50,000 values and 50,000 texts of at most 32 KiB each, and no \
             member named twice in one object.",
            "id: custom. and a slug of lowercase letters and digits joined by single hyphens, and not a name \
             the shell keeps.",
            "stage, companion and panel content: the block is installed, may sit in that region, and its props \
             and bindings fit its descriptor. A page block names a page of this view. A panel block names an \
             installed panel that is not the shell's own.",
            "chrome: bridge and status parts exist and none is listed twice. Context menus are for cell, column, \
             row or sheet-tab. With a ribbon, menus take no mnemonic. Toolbar IDs are unique and not reserved.",
            "Command nodes: IDs are unique in their tree, a mnemonic is a letter of the label and is not taken \
             beside it, a node has the children and choices its kind takes, and each command is installed and \
             takes the given arguments.",
            KEYS,
            "commands: each ID starts with skin., steps name installed commands with arguments that fit, no \
             command runs itself, and there are at most 256 commands of at most 1,000 steps.",
            "requires: each extension is installed in a version that fits.",
            PARTS,
            THEME,
            BOUND,
        ],
    },
    Kind {
        name: "dna.arrangement/1",
        root: "Arrangement",
        file: "dna.arrangement-1.schema.json",
        semantic: &[
            "id: a slug of lowercase letters and digits joined by single hyphens or dots, at most 64 bytes. \
             name is not blank.",
            "views is not empty, no view or tool is listed twice, and first is one of views.",
            "Against an installation: each view is an installed view and each tool an installed tool, and a \
             view that cannot open now is reported when the arrangement is resolved.",
        ],
    },
    Kind {
        name: "dna.skin/1",
        root: "SkinManifest",
        file: "dna.skin-1.schema.json",
        semantic: &[
            "id and name are not blank. extends, when given, is dna:default or dna:explorer.",
            THEME,
            KEYS,
            "commands: each ID starts with skin. and is unique, has a label and steps, and no step names \
             another skin. command.",
            PARTS,
            BOUND,
        ],
    },
    Kind {
        name: "dna.page/1",
        root: "Page",
        file: "dna.page-1.schema.json",
        semantic: &[PARTS, BOUND],
    },
    Kind {
        name: "dna.deployment/1",
        root: "Deployment",
        file: "dna.deployment-1.schema.json",
        semantic: &[
            "revision is not blank. A locked deployment has an arrangement.",
            "arrangement: the rules of dna.arrangement/1, and each view it names is one of DNA Calc's own or one \
             of bundled_views.",
            "bundled_views: no ID twice, and each one passes every rule of dna.view/1 in this installation.",
        ],
    },
];

/// Types whose reader is written by hand, so their shape is stated here. A hand-written reader that is
/// reached and not listed stops the generator.
fn stated(name: &str) -> Option<Value> {
    match name {
        "AnchorId" => Some(json!({
            "description": "A stable identifier in UUID notation (8-4-4-4-12 hexadecimal digits), not all zeros.",
            "type": "string", "format": "uuid", "minLength": 36, "maxLength": 36,
            "pattern": "^[0-9A-Fa-f]{8}-[0-9A-Fa-f]{4}-[0-9A-Fa-f]{4}-[0-9A-Fa-f]{4}-[0-9A-Fa-f]{12}$",
            "not": { "const": "00000000-0000-0000-0000-000000000000" }
        })),
        _ => None,
    }
}

// ---------------------------------------------------------------------------------------------------------
// The definitions, read from the sources.

fn serde_parts(attrs: &[syn::Attribute]) -> Vec<String> {
    let mut parts = Vec::new();
    for attr in attrs {
        let syn::Meta::List(list) = &attr.meta else { continue };
        if !list.path.is_ident("serde") {
            continue;
        }
        let (mut depth, mut quoted, mut part) = (0_i32, false, String::new());
        for ch in list.tokens.to_string().chars() {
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

fn values<'a>(parts: &'a [String], key: &'a str) -> impl Iterator<Item = String> + 'a {
    parts.iter().filter_map(move |part| {
        let (name, value) = part.split_once('=')?;
        (name.trim() == key).then(|| value.trim().trim_matches('"').to_owned())
    })
}

fn value(parts: &[String], key: &str) -> Option<String> {
    values(parts, key).next()
}

fn flag(parts: &[String], key: &str) -> bool {
    parts.iter().any(|part| part == key)
}

fn named(parts: &[String], key: &str) -> bool {
    flag(parts, key) || value(parts, key).is_some()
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

fn derives(attrs: &[syn::Attribute], name: &str) -> bool {
    attrs.iter().any(|attr| match &attr.meta {
        syn::Meta::List(list) if list.path.is_ident("derive") => {
            list.tokens.to_string().split(',').any(|derived| derived.trim().rsplit("::").next().is_some_and(|last| last.trim() == name))
        }
        _ => false,
    })
}

fn words(name: &str) -> Vec<String> {
    let mut words: Vec<String> = Vec::new();
    for ch in name.chars() {
        if ch == '_' {
            words.push(String::new());
        } else if ch.is_uppercase() || words.is_empty() {
            words.push(ch.to_lowercase().collect());
        } else {
            words.last_mut().expect("a word").push(ch);
        }
    }
    words.into_iter().filter(|word| !word.is_empty()).collect()
}

/// A name as serde's `rename_all` writes it.
fn renamed(name: &str, rule: Option<&str>) -> Result<String, String> {
    let words = words(name);
    Ok(match rule {
        None => name.to_owned(),
        Some("kebab-case") => words.join("-"),
        Some("snake_case") => words.join("_"),
        Some("lowercase") => words.concat(),
        Some(other) => return Err(format!("rename_all = {other:?} is not one the schema generator writes")),
    })
}

/// Every struct and enum of the crates, by name. Where two crates have the name, the nearest crate's counts.
pub struct Sources {
    items: BTreeMap<String, syn::Item>,
}

impl Sources {
    pub fn load(root: &Path) -> Result<Self, String> {
        let mut items = BTreeMap::new();
        for krate in CRATES {
            let lib = root.join(krate).join("src").join("lib.rs");
            for file in crate::rust_source::crate_sources(root, &[lib])? {
                Self::collect(file.syntax.items, &mut items);
            }
        }
        Ok(Self { items })
    }

    #[cfg(test)]
    fn of(source: &str) -> Self {
        let mut items = BTreeMap::new();
        Self::collect(syn::parse_file(source).expect("the source parses").items, &mut items);
        Self { items }
    }

    fn collect(found: Vec<syn::Item>, items: &mut BTreeMap<String, syn::Item>) {
        for item in found {
            let name = match &item {
                syn::Item::Struct(definition) => definition.ident.to_string(),
                syn::Item::Enum(definition) => definition.ident.to_string(),
                _ => {
                    if let syn::Item::Mod(syn::ItemMod { content: Some((_, inner)), .. }) = item {
                        Self::collect(inner, items);
                    }
                    continue;
                }
            };
            items.entry(name).or_insert(item);
        }
    }
}

struct Builder<'a> {
    sources: &'a Sources,
    defs: BTreeMap<String, Value>,
    pending: Vec<String>,
    problems: Vec<String>,
}

fn last_segment(ty: &syn::Type) -> Option<(&syn::PathSegment, Vec<&syn::Type>)> {
    let syn::Type::Path(path) = ty else { return None };
    let last = path.path.segments.last()?;
    let inner = match &last.arguments {
        syn::PathArguments::AngleBracketed(arguments) => arguments
            .args
            .iter()
            .filter_map(|argument| match argument {
                syn::GenericArgument::Type(inner) => Some(inner),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    };
    Some((last, inner))
}

fn whole(minimum: i128, maximum: Option<i128>) -> Value {
    let mut schema = json!({ "type": "integer", "minimum": minimum as i64 });
    if let Some(maximum) = maximum {
        schema["maximum"] = json!(maximum as i64);
    }
    schema
}

fn described(mut schema: Value, doc: &str) -> Value {
    if !doc.is_empty()
        && let Some(object) = schema.as_object_mut()
    {
        // A reference with a description beside it is allowed in 2020-12.
        object.insert("description".into(), doc.into());
    }
    schema
}

impl Builder<'_> {
    fn problem(&mut self, text: String) {
        self.problems.push(text);
    }

    fn type_schema(&mut self, ty: &syn::Type) -> Value {
        match ty {
            syn::Type::Tuple(tuple) => {
                let items: Vec<Value> = tuple.elems.iter().map(|inner| self.type_schema(inner)).collect();
                json!({ "type": "array", "prefixItems": items, "items": false, "minItems": tuple.elems.len(), "maxItems": tuple.elems.len() })
            }
            syn::Type::Reference(reference) => self.type_schema(&reference.elem),
            syn::Type::Paren(inner) => self.type_schema(&inner.elem),
            syn::Type::Group(inner) => self.type_schema(&inner.elem),
            _ => {
                let Some((segment, inner)) = last_segment(ty) else {
                    self.problem("a member has a type the schema generator cannot read".into());
                    return json!({});
                };
                let name = segment.ident.to_string();
                let first = |builder: &mut Self| inner.first().map(|inner| builder.type_schema(inner)).unwrap_or(json!({}));
                match name.as_str() {
                    "String" | "str" => json!({ "type": "string" }),
                    "char" => json!({ "type": "string", "minLength": 1, "maxLength": 1 }),
                    "bool" => json!({ "type": "boolean" }),
                    "u8" => whole(0, Some(u8::MAX.into())),
                    "u16" => whole(0, Some(u16::MAX.into())),
                    "u32" => whole(0, Some(u32::MAX.into())),
                    "u64" | "usize" => whole(0, None),
                    "NonZeroU8" => whole(1, Some(u8::MAX.into())),
                    "NonZeroU16" => whole(1, Some(u16::MAX.into())),
                    "NonZeroU32" => whole(1, Some(u32::MAX.into())),
                    "i32" => json!({ "type": "integer", "minimum": i32::MIN, "maximum": i32::MAX }),
                    "i64" => json!({ "type": "integer" }),
                    "f64" => json!({ "type": "number" }),
                    "Value" => json!({}),
                    "Box" => first(self),
                    "Option" => json!({ "anyOf": [first(self), { "type": "null" }] }),
                    "Vec" => json!({ "type": "array", "items": first(self) }),
                    "BTreeSet" => json!({ "type": "array", "items": first(self), "uniqueItems": true }),
                    "BTreeMap" => {
                        let value = inner.get(1).map(|inner| self.type_schema(inner)).unwrap_or(json!({}));
                        json!({ "type": "object", "additionalProperties": value })
                    }
                    _ => {
                        self.pending.push(name.clone());
                        json!({ "$ref": format!("#/$defs/{name}") })
                    }
                }
            }
        }
    }

    /// What a member left out of a document reads as, where that can be said without running the code.
    fn default_of(&self, ty: &syn::Type) -> Option<Value> {
        let (segment, _) = last_segment(ty)?;
        let name = segment.ident.to_string();
        Some(match name.as_str() {
            "bool" => json!(false),
            "String" => json!(""),
            "Option" | "Value" => Value::Null,
            "Vec" | "BTreeSet" => json!([]),
            "BTreeMap" => json!({}),
            "u8" | "u16" | "u32" | "u64" | "usize" | "i32" | "i64" => json!(0),
            _ => {
                // An enum's marked variant, when it is a plain name.
                let syn::Item::Enum(definition) = self.sources.items.get(&name)? else { return None };
                let parts = serde_parts(&definition.attrs);
                let variant = definition
                    .variants
                    .iter()
                    .find(|variant| variant.attrs.iter().any(|attr| attr.path().is_ident("default")))?;
                if !matches!(variant.fields, syn::Fields::Unit) {
                    return None;
                }
                let own = serde_parts(&variant.attrs);
                json!(value(&own, "rename").or_else(|| renamed(&variant.ident.to_string(), value(&parts, "rename_all").as_deref()).ok())?)
            }
        })
    }

    /// The members of a struct or of a variant as an object schema's `properties` and `required`.
    fn members(&mut self, owner: &str, fields: &syn::FieldsNamed, rule: Option<&str>, all_default: bool) -> (Map<String, Value>, Vec<Value>) {
        let (mut properties, mut required) = (Map::new(), Vec::new());
        for field in &fields.named {
            let parts = serde_parts(&field.attrs);
            if flag(&parts, "skip") || flag(&parts, "skip_deserializing") {
                continue;
            }
            let ident = field.ident.as_ref().expect("a named member").to_string();
            let ident = ident.trim_start_matches("r#");
            for unread in ["flatten", "with", "deserialize_with"] {
                if named(&parts, unread) {
                    self.problem(format!("{owner}.{ident} uses serde({unread}), which the schema generator does not write"));
                }
            }
            let name = match value(&parts, "rename") {
                Some(name) => name,
                None => match renamed(ident, rule) {
                    Ok(name) => name,
                    Err(problem) => {
                        self.problem(format!("{owner}: {problem}"));
                        ident.to_owned()
                    }
                },
            };
            let mut schema = described(self.type_schema(&field.ty), &doc_of(&field.attrs));
            let optional = last_segment(&field.ty).is_some_and(|(segment, _)| segment.ident == "Option");
            let defaulted = all_default || named(&parts, "default");
            if defaulted
                && value(&parts, "default").is_none()
                && let Some(default) = self.default_of(&field.ty)
                && let Some(object) = schema.as_object_mut()
            {
                object.insert("default".into(), default);
            }
            if !optional && !defaulted {
                required.push(json!(name));
            }
            for alias in values(&parts, "alias") {
                properties.insert(alias, json!({ "$comment": format!("Another name for {name}."), "allOf": [schema.clone()] }));
            }
            properties.insert(name, schema);
        }
        (properties, required)
    }

    fn fields_schema(&mut self, owner: &str, fields: &syn::Fields, rule: Option<&str>, all_default: bool, closed: bool) -> Value {
        match fields {
            syn::Fields::Unit => json!({ "type": "null" }),
            syn::Fields::Unnamed(tuple) if tuple.unnamed.len() == 1 => self.type_schema(&tuple.unnamed[0].ty),
            syn::Fields::Unnamed(tuple) => {
                let items: Vec<Value> = tuple.unnamed.iter().map(|field| self.type_schema(&field.ty)).collect();
                json!({ "type": "array", "prefixItems": items, "items": false, "minItems": items.len(), "maxItems": items.len() })
            }
            syn::Fields::Named(named) => {
                let (properties, required) = self.members(owner, named, rule, all_default);
                let mut schema = json!({ "type": "object", "properties": properties, "required": required });
                if closed {
                    schema["additionalProperties"] = json!(false);
                }
                schema
            }
        }
    }

    fn define(&mut self, name: &str) -> Option<Value> {
        if let Some(stated) = stated(name) {
            return Some(stated);
        }
        let Some(item) = self.sources.items.get(name) else {
            self.problem(format!("{name} is named by a declaration and is not a struct or enum of {}", CRATES.join(", ")));
            return None;
        };
        let (attrs, ident) = match item {
            syn::Item::Struct(definition) => (&definition.attrs, &definition.ident),
            syn::Item::Enum(definition) => (&definition.attrs, &definition.ident),
            _ => return None,
        };
        if !derives(attrs, "Deserialize") {
            self.problem(format!("{ident} has a reader written by hand: state its shape in skin_reference.rs"));
            return None;
        }
        let parts = serde_parts(attrs);
        let rule = value(&parts, "rename_all");
        let closed = flag(&parts, "deny_unknown_fields");
        for unread in ["from", "try_from", "into", "remote", "content"] {
            if named(&parts, unread) {
                self.problem(format!("{name} uses serde({unread}), which the schema generator does not write"));
            }
        }
        let schema = match item {
            syn::Item::Struct(definition) => {
                self.fields_schema(name, &definition.fields, rule.as_deref(), flag(&parts, "default"), closed)
            }
            syn::Item::Enum(definition) => self.enum_schema(name, definition, &parts, rule.as_deref(), closed),
            _ => unreachable!("only structs and enums are collected"),
        };
        Some(described(schema, &doc_of(attrs)))
    }

    fn enum_schema(&mut self, name: &str, definition: &syn::ItemEnum, parts: &[String], rule: Option<&str>, closed: bool) -> Value {
        let tag = value(parts, "tag");
        let untagged = flag(parts, "untagged");
        // Each variant: the names it answers to, its documentation and its own schema.
        let mut variants = Vec::new();
        for variant in &definition.variants {
            let own = serde_parts(&variant.attrs);
            if flag(&own, "skip") || flag(&own, "skip_deserializing") {
                continue;
            }
            let written = match value(&own, "rename") {
                Some(written) => written,
                None => match renamed(&variant.ident.to_string(), rule) {
                    Ok(written) => written,
                    Err(problem) => {
                        self.problem(format!("{name}: {problem}"));
                        variant.ident.to_string()
                    }
                },
            };
            let mut names = vec![written];
            names.extend(values(&own, "alias"));
            let owner = format!("{name}::{}", variant.ident);
            let body = self.fields_schema(&owner, &variant.fields, value(&own, "rename_all").as_deref(), false, closed);
            variants.push((names, doc_of(&variant.attrs), body, matches!(variant.fields, syn::Fields::Unit)));
        }
        let one_of = |names: &[String]| if names.len() == 1 { json!({ "const": names[0] }) } else { json!({ "enum": names }) };
        if untagged {
            return json!({ "anyOf": variants.into_iter().map(|(_, doc, body, _)| described(body, &doc)).collect::<Vec<_>>() });
        }
        if let Some(tag) = tag {
            let mut options = Vec::new();
            for (names, doc, mut body, unit) in variants {
                if unit {
                    body = json!({ "type": "object", "properties": {}, "required": [] });
                }
                let Some(properties) = body.get_mut("properties").and_then(Value::as_object_mut) else {
                    self.problem(format!("{name}: a variant tagged by {tag} must have named members"));
                    continue;
                };
                properties.insert(tag.clone(), one_of(&names));
                if names.len() > 1 {
                    body["$comment"] = json!(format!("{} is the name written; {} is also read.", names[0], names[1..].join(", ")));
                }
                body["required"].as_array_mut().expect("an object schema").insert(0, json!(tag));
                options.push(described(body, &doc));
            }
            return json!({ "oneOf": options, "discriminator": { "propertyName": tag } });
        }
        // Serde's own form: a plain name, or an object with the name as its one member.
        if variants.iter().all(|(.., unit)| *unit) {
            let names: Vec<String> = variants.iter().flat_map(|(names, ..)| names.clone()).collect();
            let documented: Map<String, Value> =
                variants.iter().filter(|(_, doc, ..)| !doc.is_empty()).map(|(names, doc, ..)| (names[0].clone(), json!(doc))).collect();
            let mut schema = one_of(&names);
            if !documented.is_empty() {
                schema["x-dna-values"] = documented.into();
            }
            return schema;
        }
        let mut options = Vec::new();
        for (names, doc, body, unit) in variants {
            let option = if unit {
                one_of(&names)
            } else {
                let properties: Map<String, Value> = names.iter().map(|name| (name.clone(), body.clone())).collect();
                json!({ "type": "object", "properties": properties, "minProperties": 1, "maxProperties": 1, "additionalProperties": false })
            };
            options.push(described(option, &doc));
        }
        json!({ "oneOf": options })
    }
}

/// The schema of one document kind, or what stopped it.
pub fn schema(sources: &Sources, kind: &Kind) -> Result<Value, Vec<String>> {
    let mut builder = Builder { sources, defs: BTreeMap::new(), pending: vec![kind.root.to_owned()], problems: Vec::new() };
    while let Some(name) = builder.pending.pop() {
        if builder.defs.contains_key(&name) {
            continue;
        }
        // Held before it is read, so a definition that names itself ends.
        builder.defs.insert(name.clone(), Value::Null);
        match builder.define(&name) {
            Some(schema) => builder.defs.insert(name, schema),
            None => builder.defs.remove(&name),
        };
    }
    if !builder.problems.is_empty() {
        return Err(builder.problems);
    }
    let root = sources.items.get(kind.root).map(|item| match item {
        syn::Item::Struct(definition) => doc_of(&definition.attrs),
        _ => String::new(),
    });
    let mut out = Map::new();
    out.insert("$schema".into(), "https://json-schema.org/draft/2020-12/schema".into());
    out.insert("$id".into(), format!("urn:dnacalc:schema:{}", kind.name.replace('/', ":")).into());
    out.insert("title".into(), kind.name.into());
    if let Some(doc) = root.filter(|doc| !doc.is_empty()) {
        out.insert("description".into(), doc.into());
    }
    out.insert("$ref".into(), format!("#/$defs/{}", kind.root).into());
    out.insert("x-dna-semantic".into(), json!(kind.semantic));
    out.insert("$defs".into(), builder.defs.into_iter().collect::<Map<String, Value>>().into());
    Ok(Value::Object(out))
}

// ---------------------------------------------------------------------------------------------------------
// Reading a document with a schema. Only the keywords the generator writes are understood; any other keyword
// that constrains would be a finding of `unknown_keywords`.

const ANNOTATIONS: &[&str] = &[
    "$schema", "$id", "$defs", "$comment", "title", "description", "default", "format", "discriminator", "x-dna-semantic", "x-dna-values",
];
const CONSTRAINTS: &[&str] = &[
    "$ref", "type", "const", "enum", "properties", "required", "additionalProperties", "items", "prefixItems", "minItems", "maxItems",
    "uniqueItems", "minimum", "maximum", "minLength", "maxLength", "minProperties", "maxProperties", "anyOf", "oneOf", "allOf",
    "pattern", "not",
];

/// Whether `text` fits a pattern of the one form the generator writes: `^`, then single characters and
/// classes of characters and ranges (`[0-9A-Fa-f]`), each taken once or `{n}` times, then `$`. `None` for any
/// other pattern, which the check does not apply.
fn fits_pattern(pattern: &str, text: &str) -> Option<bool> {
    let body: Vec<char> = pattern.strip_prefix('^')?.strip_suffix('$')?.chars().collect();
    let mut wanted: Vec<Vec<(char, char)>> = Vec::new();
    let mut at = 0;
    while at < body.len() {
        let set = match body[at] {
            '[' => {
                let end = at + body[at..].iter().position(|letter| *letter == ']')?;
                let inside = &body[at + 1..end];
                let mut set = Vec::new();
                let mut index = 0;
                while index < inside.len() {
                    if inside[index] == '^' || inside[index] == '\\' {
                        return None;
                    }
                    if index + 2 < inside.len() && inside[index + 1] == '-' {
                        set.push((inside[index], inside[index + 2]));
                        index += 3;
                    } else {
                        set.push((inside[index], inside[index]));
                        index += 1;
                    }
                }
                at = end + 1;
                set
            }
            letter if letter.is_ascii_alphanumeric() || letter == '-' => {
                at += 1;
                vec![(letter, letter)]
            }
            _ => return None,
        };
        let mut times = 1;
        if body.get(at) == Some(&'{') {
            let end = at + body[at..].iter().position(|letter| *letter == '}')?;
            times = body[at + 1..end].iter().collect::<String>().parse::<usize>().ok()?;
            at = end + 1;
        }
        wanted.extend(std::iter::repeat_n(set, times));
    }
    let letters: Vec<char> = text.chars().collect();
    Some(letters.len() == wanted.len() && letters.iter().zip(&wanted).all(|(letter, set)| set.iter().any(|(from, to)| from <= letter && letter <= to)))
}

/// Keywords in a schema that [`violations`] would pass over without applying.
pub fn unknown_keywords(schema: &Value) -> BTreeSet<String> {
    fn walk(schema: &Value, out: &mut BTreeSet<String>) {
        let Some(object) = schema.as_object() else { return };
        for (key, value) in object {
            match key.as_str() {
                "properties" | "$defs" => value.as_object().into_iter().flatten().for_each(|(_, inner)| walk(inner, out)),
                "anyOf" | "oneOf" | "allOf" | "prefixItems" => value.as_array().into_iter().flatten().for_each(|inner| walk(inner, out)),
                "items" | "additionalProperties" | "not" => walk(value, out),
                "pattern" if value.as_str().is_none_or(|pattern| fits_pattern(pattern, "").is_none()) => {
                    out.insert(format!("pattern {value}"));
                }
                key if ANNOTATIONS.contains(&key) || CONSTRAINTS.contains(&key) => {}
                key => {
                    out.insert(key.to_owned());
                }
            }
        }
    }
    let mut out = BTreeSet::new();
    walk(schema, &mut out);
    out
}

fn step(path: &str, member: &str) -> String {
    if path.is_empty() { member.to_owned() } else { format!("{path}.{member}") }
}

/// Where a document departs from a schema: the path of each place, as the runtime writes paths, and why.
pub fn violations(document: &Value, schema: &Value) -> Vec<(String, String)> {
    let mut out = Vec::new();
    apply(document, schema, schema, "", &mut out);
    out
}

fn kind_of(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}

fn apply(value: &Value, schema: &Value, root: &Value, path: &str, out: &mut Vec<(String, String)>) {
    let schema = match schema {
        Value::Bool(true) => return,
        Value::Bool(false) => return out.push((path.to_owned(), "nothing is allowed here".into())),
        Value::Object(schema) => schema,
        _ => return,
    };
    if let Some(reference) = schema.get("$ref").and_then(Value::as_str) {
        match reference.strip_prefix('#').and_then(|pointer| root.pointer(pointer)) {
            Some(target) => apply(value, target, root, path, out),
            None => out.push((path.to_owned(), format!("the schema names {reference}, which it does not hold"))),
        }
    }
    if let Some(wanted) = schema.get("type").and_then(Value::as_str) {
        let fits = match wanted {
            "integer" => value.as_i64().is_some() || value.as_u64().is_some() || value.as_f64().is_some_and(|number| number.fract() == 0.0),
            wanted => kind_of(value) == wanted,
        };
        if !fits {
            return out.push((path.to_owned(), format!("expected {wanted}, found {}", kind_of(value))));
        }
    }
    if let Some(only) = schema.get("const")
        && only != value
    {
        out.push((path.to_owned(), format!("expected {only}")));
    }
    if let Some(allowed) = schema.get("enum").and_then(Value::as_array)
        && !allowed.contains(value)
    {
        out.push((path.to_owned(), format!("{value} is not one of {}", Value::Array(allowed.clone()))));
    }
    if let Some(number) = value.as_f64() {
        if schema.get("minimum").and_then(Value::as_f64).is_some_and(|minimum| number < minimum) {
            out.push((path.to_owned(), format!("{value} is below {}", schema["minimum"])));
        }
        if schema.get("maximum").and_then(Value::as_f64).is_some_and(|maximum| number > maximum) {
            out.push((path.to_owned(), format!("{value} is above {}", schema["maximum"])));
        }
    }
    if let Some(refused) = schema.get("not")
        && violations(value, &json!({ "$defs": root.get("$defs"), "allOf": [refused] })).is_empty()
    {
        out.push((path.to_owned(), format!("{value} is not allowed here")));
    }
    if let Some(text) = value.as_str() {
        if let Some(pattern) = schema.get("pattern").and_then(Value::as_str)
            && fits_pattern(pattern, text) == Some(false)
        {
            out.push((path.to_owned(), format!("{value} does not fit {pattern}")));
        }
        let length = text.chars().count() as u64;
        if schema.get("minLength").and_then(Value::as_u64).is_some_and(|minimum| length < minimum)
            || schema.get("maxLength").and_then(Value::as_u64).is_some_and(|maximum| length > maximum)
        {
            out.push((path.to_owned(), format!("a text of {length} characters does not fit")));
        }
    }
    if let Some(list) = value.as_array() {
        let count = list.len() as u64;
        if schema.get("minItems").and_then(Value::as_u64).is_some_and(|minimum| count < minimum)
            || schema.get("maxItems").and_then(Value::as_u64).is_some_and(|maximum| count > maximum)
        {
            out.push((path.to_owned(), format!("a list of {count} does not fit")));
        }
        let prefix = schema.get("prefixItems").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
        for (index, item) in list.iter().enumerate() {
            let at = format!("{path}[{index}]");
            match (prefix.get(index), schema.get("items")) {
                (Some(own), _) => apply(item, own, root, &at, out),
                (None, Some(rest)) => apply(item, rest, root, &at, out),
                (None, None) => {}
            }
        }
        if schema.get("uniqueItems") == Some(&json!(true)) {
            for (index, item) in list.iter().enumerate() {
                if list[..index].contains(item) {
                    out.push((format!("{path}[{index}]"), "listed twice".into()));
                }
            }
        }
    }
    if let Some(object) = value.as_object() {
        let count = object.len() as u64;
        if schema.get("minProperties").and_then(Value::as_u64).is_some_and(|minimum| count < minimum)
            || schema.get("maxProperties").and_then(Value::as_u64).is_some_and(|maximum| count > maximum)
        {
            out.push((path.to_owned(), format!("an object of {count} members does not fit")));
        }
        let properties = schema.get("properties").and_then(Value::as_object);
        for name in schema.get("required").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str) {
            if !object.contains_key(name) {
                out.push((step(path, name), "missing".into()));
            }
        }
        for (name, member) in object {
            let at = step(path, name);
            match (properties.and_then(|properties| properties.get(name)), schema.get("additionalProperties")) {
                (Some(own), _) => apply(member, own, root, &at, out),
                (None, Some(Value::Bool(false))) => out.push((at, "unknown member".into())),
                (None, Some(rest)) => apply(member, rest, root, &at, out),
                (None, None) => {}
            }
        }
    }
    for all in schema.get("allOf").and_then(Value::as_array).into_iter().flatten() {
        apply(value, all, root, path, out);
    }
    for (keyword, exactly_one) in [("anyOf", false), ("oneOf", true)] {
        let Some(options) = schema.get(keyword).and_then(Value::as_array) else { continue };
        let tried: Vec<Vec<(String, String)>> = options
            .iter()
            .map(|option| {
                let mut found = Vec::new();
                apply(value, option, root, path, &mut found);
                found
            })
            .collect();
        let fitting = tried.iter().filter(|found| found.is_empty()).count();
        if fitting == 0 {
            // The nearest option says most: the one a discriminator picks, else the one with the fewest faults.
            let tag = schema.get("discriminator").and_then(|tagged| tagged.get("propertyName")).and_then(Value::as_str);
            let picked: Option<&Vec<(String, String)>> = tag.and_then(|tag| {
                let at = step(path, tag);
                tried.iter().find(|found| found.iter().all(|(path, _)| *path != at))
            });
            if let (Some(tag), None) = (tag, picked) {
                let written = value.get(tag).cloned().unwrap_or(Value::Null);
                out.push((step(path, tag), format!("{written} names none of the {} forms allowed here", options.len())));
                continue;
            }
            match picked.or_else(|| tried.iter().min_by_key(|found| found.len())) {
                Some(nearest) if tag.is_some() || options.len() == 1 => out.extend(nearest.iter().cloned()),
                Some(nearest) => {
                    let (at, reason) = nearest.first().cloned().unwrap_or_default();
                    out.push((at, format!("fits none of the {} forms allowed here; nearest: {reason}", options.len())));
                }
                None => {}
            }
        } else if exactly_one && fitting > 1 {
            out.push((path.to_owned(), format!("fits {fitting} of the forms allowed here, and must fit one")));
        }
    }
}

// ---------------------------------------------------------------------------------------------------------
// The catalogue.

/// A document that must be refused, made from a shipped example by setting members.
#[derive(Clone, Debug, serde::Deserialize)]
struct Refused {
    why: String,
    /// The example it is made from, by file name.
    of: String,
    /// JSON pointers and what to put there.
    set: BTreeMap<String, Value>,
    /// The workbook the bindings are resolved in: `blank` for a new one, or a workbook of the examples folder.
    #[serde(default)]
    workbook: Option<String>,
    /// The path of the first fault.
    path: String,
}

fn read_json(root: &Path, rel: &str) -> Result<Value, String> {
    let text = fs::read_to_string(root.join(rel)).map_err(|error| format!("cannot read {rel}: {error}"))?;
    serde_json::from_str(&text).map_err(|error| format!("{rel}: {error}"))
}

/// The shipped documents: every `.json` under the examples folder except the refused cases, by path.
fn examples(root: &Path) -> Result<Vec<(String, Value)>, String> {
    fn walk(root: &Path, rel: &str, out: &mut Vec<String>) -> Result<(), String> {
        let mut entries: Vec<_> = fs::read_dir(root.join(rel))
            .map_err(|error| format!("cannot list {rel}: {error}"))?
            .flatten()
            .collect();
        entries.sort_by_key(|entry| entry.file_name());
        for entry in entries {
            let name = format!("{rel}/{}", entry.file_name().to_string_lossy());
            if entry.path().is_dir() {
                walk(root, &name, out)?;
            } else if name.ends_with(".json") && name != REFUSED {
                out.push(name);
            }
        }
        Ok(())
    }
    let mut names = Vec::new();
    walk(root, EXAMPLES, &mut names)?;
    names.into_iter().map(|name| read_json(root, &name).map(|document| (name, document))).collect()
}

fn set_pointer(document: &mut Value, pointer: &str, value: Value) -> Result<(), String> {
    let (parent, name) = pointer.rsplit_once('/').ok_or_else(|| format!("{pointer} is not a JSON pointer"))?;
    match document.pointer_mut(parent) {
        Some(Value::Array(list)) => {
            let index: usize = name.parse().map_err(|_| format!("{pointer}: not an index"))?;
            *list.get_mut(index).ok_or_else(|| format!("{pointer}: no such item"))? = value;
        }
        Some(Value::Object(object)) => {
            object.insert(name.to_owned(), value);
        }
        _ => return Err(format!("{pointer}: no such place")),
    }
    Ok(())
}

/// Resolves each binding of a document in a workbook, as `dnacalc skin validate --workbook` does.
fn binding_faults(document: &dna_skin_runtime::skin::Document, workbook: Vec<u8>) -> Vec<dna_skin_runtime::blocks::Fault> {
    use calc_skin::{Origin, WritePolicy};
    let session = calc_host::HostSession::open(
        std::sync::Arc::new(calc_host::MemorySource::new(workbook)),
        &calc_host::OpenPolicy::default(),
        calc_host::HostOptions { calc_mode: Some(calc_host::CalcMode::Manual), ..calc_host::HostOptions::default() },
    )
    .expect("the workbook opens");
    let host = calc_skin_host::SkinHost::with_read_only(session, true);
    let port = host.connect(Origin::Automation, WritePolicy::Look);
    dna_skin_runtime::skin::unbound(document, &port).expect("the workbook answers")
}

/// Everything the catalogue and the check are made from.
pub struct Reference {
    pub schemas: Vec<(&'static Kind, Value)>,
    pub catalogue: Value,
    pub findings: Vec<String>,
}

/// Each starting point of the Studio as a view document, by its path in the examples folder.
fn starters() -> Vec<(String, Value)> {
    dna_skin_runtime::starters::Starter::ALL
        .into_iter()
        .map(|starter| {
            let view = starter.view(calc_skin::ViewId(format!("custom.{}", starter.key())));
            (format!("{EXAMPLES}/starters/{}.dnaview.json", starter.key()), serde_json::to_value(view).expect("a view is plain data"))
        })
        .collect()
}

fn kind_named(document: &Value) -> Option<&'static Kind> {
    let name = document.get("schema")?.as_str()?;
    KINDS.iter().find(|kind| kind.name == name)
}

pub fn reference(root: &Path) -> Result<Reference, String> {
    let sources = Sources::load(root)?;
    let mut findings = Vec::new();
    let mut schemas = Vec::new();
    for kind in KINDS {
        match schema(&sources, kind) {
            Ok(schema) => {
                for keyword in unknown_keywords(&schema) {
                    findings.push(format!("the schema of {} uses {keyword}, which the check does not apply", kind.name));
                }
                schemas.push((kind, schema));
            }
            Err(problems) => findings.extend(problems.into_iter().map(|problem| format!("{}: {problem}", kind.name))),
        }
    }
    let installation = fs::read_to_string(root.join(INSTALLATION)).map_err(|error| format!("cannot read {INSTALLATION}: {error}"))?;
    let installed = dna_skin_runtime::view::Installed::from_json(&installation).map_err(|error| format!("{INSTALLATION}: {error}"))?;
    let schema_of = |kind: &Kind| schemas.iter().find(|(known, _)| known.name == kind.name).map(|(_, schema)| schema);

    // Every shipped document is read both ways.
    // The Studio's starting points are written from the code that offers them, so the file an author reads is
    // the view a person gets. What is on disk is compared with them by the check.
    let mut shipped = examples(root)?;
    let starters = starters();
    shipped.retain(|(name, _)| !starters.iter().any(|(starter, _)| starter == name));
    shipped.extend(starters.iter().cloned());
    shipped.sort_by(|left, right| left.0.cmp(&right.0));
    let mut minimal: BTreeMap<String, Value> = BTreeMap::new();
    let mut listed = Vec::new();
    for (name, document) in &shipped {
        let Some(kind) = kind_named(document) else {
            findings.push(format!("{name}: the schema member names none of the kinds"));
            continue;
        };
        if let Some(schema) = schema_of(kind) {
            for (path, reason) in violations(document, schema) {
                findings.push(format!("{name}: the schema refuses it at {path}: {reason}"));
            }
        }
        let read = if kind.name == "dna.deployment/1" {
            dna_skin_runtime::workspace::deployment_faults(&document.to_string(), installed.known()).map(|_| ())
        } else {
            dna_skin_runtime::skin::faults_in(&document.to_string(), installed.known()).map(|_| ())
        };
        if let Err(faults) = read {
            findings.extend(faults.iter().map(|fault| format!("{name}: the runtime refuses it at {fault}")));
        }
        let short = name.strip_prefix(GUIDE).unwrap_or(name).trim_start_matches('/').to_owned();
        if let Some(region) = name.strip_prefix(&format!("{EXAMPLES}/minimal/")).and_then(|file| file.strip_suffix(".json")) {
            minimal.insert(region.to_owned(), json!({ "file": short, "document": document }));
        }
        listed.push(json!({ "file": short, "schema": kind.name }));
    }

    // Every broken document is refused at the path it names. One the schema alone refuses says so.
    let cases: Vec<Refused> = serde_json::from_value(read_json(root, REFUSED)?).map_err(|error| format!("{REFUSED}: {error}"))?;
    let mut refusals = Vec::new();
    for case in &cases {
        let Some((_, base)) = shipped.iter().find(|(name, _)| name.ends_with(&format!("/{}", case.of))) else {
            findings.push(format!("{REFUSED}: {}: there is no example called {}", case.why, case.of));
            continue;
        };
        let mut document = base.clone();
        for (pointer, value) in &case.set {
            if let Err(problem) = set_pointer(&mut document, pointer, value.clone()) {
                findings.push(format!("{REFUSED}: {}: {problem}", case.why));
            }
        }
        let by_schema: Vec<(String, String)> =
            kind_named(&document).and_then(schema_of).map(|schema| violations(&document, schema)).unwrap_or_default();
        let by_runtime = match dna_skin_runtime::skin::faults_in(&document.to_string(), installed.known()) {
            Err(faults) => faults,
            Ok(valid) => match case.workbook.as_deref() {
                None => Vec::new(),
                Some("blank") => binding_faults(&valid.document, calc_host::blank_package()),
                // Any other name is a workbook of the examples folder.
                Some(name) => match fs::read(root.join(EXAMPLES).join(name)) {
                    Ok(bytes) => binding_faults(&valid.document, bytes),
                    Err(error) => {
                        findings.push(format!("{REFUSED}: {}: cannot read the workbook {name}: {error}", case.why));
                        continue;
                    }
                },
            },
        };
        let Some(first) = by_runtime.first() else {
            findings.push(format!("{REFUSED}: {}: the runtime accepts the document", case.why));
            continue;
        };
        if first.path != case.path {
            findings.push(format!("{REFUSED}: {}: refused at {:?} and not at {:?} ({})", case.why, first.path, case.path, first.reason));
        }
        refusals.push(json!({
            "why": case.why,
            "of": case.of,
            "set": case.set,
            "needs_workbook": case.workbook.is_some(),
            // `blank`, or a workbook of the examples folder.
            "workbook": case.workbook,
            "path": first.path,
            "reason": first.reason,
            "schema_refuses": by_schema.first().map(|(path, reason)| json!({ "path": path, "reason": reason })),
        }));
    }

    // A region a document can fill has a minimal document; one for a region that is not there is stale.
    let mut regions: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for block in installed.blocks.iter() {
        for region in &block.regions {
            let region = serde_json::to_value(region).ok().and_then(|region| region.as_str().map(str::to_owned)).unwrap_or_default();
            regions.entry(region).or_default().push(block.id.clone());
        }
    }
    // Dialogs and menus open above the page by themselves: no document places a block there.
    const NOT_PLACED: &[&str] = &["overlay"];
    for region in regions.keys().filter(|region| !NOT_PLACED.contains(&region.as_str())) {
        if !minimal.contains_key(region) {
            findings.push(format!("no minimal document for the region {region}: add {EXAMPLES}/minimal/{region}.json"));
        }
    }
    for region in minimal.keys().filter(|region| !regions.contains_key(*region)) {
        findings.push(format!("{EXAMPLES}/minimal/{region}.json is for a region no installed block sits in"));
    }
    let regions: Vec<Value> = regions
        .into_iter()
        .map(|(region, blocks)| {
            json!({
                "region": region,
                "blocks": blocks,
                "placed_by_documents": !NOT_PLACED.contains(&region.as_str()),
                "minimal": minimal.get(&region),
            })
        })
        .collect();

    let notes: BTreeMap<String, String> = serde_json::from_value(read_json(root, NOTES)?).map_err(|error| format!("{NOTES}: {error}"))?;
    for (id, line) in &notes {
        if !installed.commands.iter().any(|(known, _)| known == id) {
            findings.push(format!("{NOTES}: {id} is not an installed command"));
        }
        if line.trim().is_empty() || line.contains('\n') {
            findings.push(format!("{NOTES}: {id} needs one line that is not empty"));
        }
    }
    for (id, _) in &installed.commands {
        if !notes.contains_key(id.as_str()) {
            findings.push(format!("{NOTES}: {id} has no line. Read its handler and say in one line what it does"));
        }
    }
    let commands: Vec<Value> = installed
        .commands
        .iter()
        .map(|(id, args)| {
            let mut command = json!({ "id": id, "args": args.schema() });
            if let Some(line) = notes.get(id.as_str()) {
                command["does"] = json!(line);
            }
            if let Some(Value::Object(about)) = installed.about.get(id).and_then(|about| serde_json::to_value(about).ok()) {
                command.as_object_mut().expect("an object").extend(about);
            }
            command
        })
        .collect();
    let layers = ["safety", "editor", "component", "skin", "view", "shell"];
    let catalogue = json!({
        "catalogue": CATALOGUE_SCHEMA,
        "contract": format!("{}.{}", calc_skin::CONTRACT_MAJOR, calc_skin::CONTRACT_MINOR),
        "schemas": KINDS.iter().map(|kind| json!({
            "schema": kind.name, "file": format!("schemas/{}", kind.file), "semantic": kind.semantic,
        })).collect::<Vec<_>>(),
        "regions": regions,
        "blocks": installed.blocks.iter().collect::<Vec<_>>(),
        "commands": commands,
        "names": {
            "view_id": {
                "rule": "custom. and one slug: lowercase letters and digits joined by single hyphens, with no further dot.",
                "kept": dna_skin_runtime::view::SHELL_NAMES.iter().chain(calc_skin::Arrangement::BUILT_IN.iter()).collect::<Vec<_>>(),
                "kept_rule": "The slug after custom. may not be one of kept, nor one of reserved or a name that starts with one of reserved and a dot or a hyphen.",
            },
            "toolbar_id": {
                "rule": "At most 128 bytes: names joined by dots, each of 1 to 64 lowercase letters, digits, hyphens or underscores, unique among the view's toolbars. Not one of reserved, nor a name that starts with one of reserved and a dot or a hyphen.",
            },
            "reserved": dna_skin_runtime::blocks::RESERVED,
        },
        "tools": installed.tools,
        "icons": {
            "names": installed.icons,
            "rule": "An icon is one of names, a colour #RRGGBB (drawn as a swatch), or a blend of colours: #RRGGBB>#RRGGBB from left to right, #RRGGBB/#RRGGBB from the top down. A place whose icon is not known shows its label.",
        },
        "keyboard": {
            "profile": dna_skin_runtime::view::PROFILE,
            "chord": "Modifiers joined to one key by +, in any order and any case: Ctrl (or Control), Alt, Shift, Meta (or Cmd, Win). The key is the last part: one character (a letter in either case, a digit, a sign; Ctrl++ is the plus key), Space, Esc, or a key name as browsers report it in KeyboardEvent.key, such as Enter, Tab, ArrowLeft, PageDown, Home, Delete, F1 to F12.",
            "safety_keys": dna_skin_runtime::commands::Keymap::SAFETY_KEYS,
            "not_checked": "A browser and the system keep some chords for themselves, and those never reach a page: in Chrome Ctrl+N, Ctrl+T and Ctrl+W, for one. DNA Calc has no list of them and skin validate does not refuse them. Try a chord in the window it is for.",
            "in_a_field": "While the focus is in a text box, a list or a page's input, only a chord with Alt reaches the keymap, and Escape from a page's input.",
            "layers": layers,
            "rule": "For one chord the binding of the earliest layer whose condition holds runs; within a layer the latest binding. A document cannot bind a chord of the safety layer.",
        },
        "panels": installed.panels,
        "extensions": installed.extensions,
        "examples": listed,
        "refusals": refusals,
    });
    Ok(Reference { schemas, catalogue, findings })
}

fn pretty(value: &Value) -> String {
    serde_json::to_string_pretty(value).expect("plain data") + "\n"
}

/// The catalogue file: readable at the top, one block or command to a line so that two changes seldom meet.
fn catalogue_text(catalogue: &Value) -> String {
    let mut out = String::from("{\n");
    let members = catalogue.as_object().expect("the catalogue is an object");
    for (index, (name, value)) in members.iter().enumerate() {
        let last = index + 1 == members.len();
        match value {
            Value::Array(list) if matches!(name.as_str(), "blocks" | "commands" | "refusals" | "examples" | "regions") => {
                let _ = writeln!(out, "  {}: [", json!(name));
                for (at, entry) in list.iter().enumerate() {
                    let _ = writeln!(out, "    {}{}", entry, if at + 1 == list.len() { "" } else { "," });
                }
                out.push_str("  ]");
            }
            value => {
                let text = serde_json::to_string_pretty(value).expect("plain data").replace('\n', "\n  ");
                let _ = write!(out, "  {}: {text}", json!(name));
            }
        }
        out.push_str(if last { "\n" } else { ",\n" });
    }
    out.push_str("}\n");
    out
}

fn cell(text: &str) -> String {
    text.replace('|', "\\|").replace('\n', " ")
}

fn render(reference: &Reference) -> String {
    let catalogue = &reference.catalogue;
    let text = |value: &Value| value.as_str().unwrap_or_default().to_owned();
    let list = |value: &Value| value.as_array().into_iter().flatten().map(|item| item.as_str().map(str::to_owned).unwrap_or_else(|| item.to_string())).collect::<Vec<_>>();
    let mut out = String::new();
    let _ = write!(
        out,
        "# Skin catalogue\n\n\
         Generated by `cargo xtask skin-reference --write`. Do not edit it by hand: `cargo xtask skin-reference \
         --check` fails when it differs from the definitions. The same data is in `{CATALOGUE}`, and \
         `dnacalc skin catalogue --json` prints it.\n\n\
         Catalogue `{}`, view contract {}. {} blocks, {} commands, {} panels.\n\n",
        text(&catalogue["catalogue"]),
        text(&catalogue["contract"]),
        catalogue["blocks"].as_array().map_or(0, Vec::len),
        catalogue["commands"].as_array().map_or(0, Vec::len),
        catalogue["panels"].as_array().map_or(0, Vec::len),
    );
    out.push_str("## Documents\n\n| Schema | File | Definitions |\n|---|---|---|\n");
    for (kind, schema) in &reference.schemas {
        let _ = writeln!(out, "| `{}` | `{GUIDE}/schemas/{}` | {} |", kind.name, kind.file, schema["$defs"].as_object().map_or(0, Map::len));
    }
    out.push_str("\nA schema says which shapes are read. What follows needs the installation or the workbook, so only \
                  `dnacalc skin validate` decides it.\n\n");
    for kind in KINDS {
        let _ = writeln!(out, "**{}**\n", kind.name);
        for rule in kind.semantic {
            let _ = writeln!(out, "- {rule}");
        }
        out.push('\n');
    }
    out.push_str("## Regions\n\n| Region | Blocks | Minimal document |\n|---|---|---|\n");
    for region in catalogue["regions"].as_array().into_iter().flatten() {
        let minimal = match region["minimal"]["file"].as_str() {
            Some(file) => format!("`{file}`"),
            None => "No document places a block here.".into(),
        };
        let _ = writeln!(out, "| {} | {} | {minimal} |", text(&region["region"]), list(&region["blocks"]).join(", "));
    }
    out.push_str("\n## Blocks\n\n| Block | Regions | Properties | Slots | Commands | States | Focus | How many |\n|---|---|---|---|---|---|---|---|\n");
    for block in catalogue["blocks"].as_array().into_iter().flatten() {
        let required = list(&block["props_schema"]["required"]);
        let props: Vec<String> = block["props_schema"]["properties"]
            .as_object()
            .into_iter()
            .flatten()
            .map(|(name, _)| if required.contains(name) { format!("{name} (required)") } else { name.clone() })
            .collect();
        let slots: Vec<String> = block["slots"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|slot| {
                let mut said = format!("{}: {}, {}", text(&slot["name"]), text(&slot["source_kind"]), text(&slot["direction"]));
                if slot["required"] == json!(true) {
                    said.push_str(", required");
                }
                said
            })
            .collect();
        let commands: Vec<String> = block["commands"].as_array().into_iter().flatten().map(|command| text(&command["id"])).collect();
        let _ = writeln!(
            out,
            "| `{}` {} | {} | {} | {} | {} | {} | {} | {} |",
            text(&block["id"]),
            cell(&text(&block["label"])),
            list(&block["regions"]).join(", "),
            cell(&props.join(", ")),
            cell(&slots.join("; ")),
            cell(&commands.join(", ")),
            list(&block["states"]).join(", "),
            text(&block["focus"]),
            text(&block["cardinality"]),
        );
    }
    let _ = write!(
        out,
        "\n## Keys\n\nProfile `{}`. Layers, first to win: {}. {}\n",
        text(&catalogue["keyboard"]["profile"]),
        list(&catalogue["keyboard"]["layers"]).join(", "),
        text(&catalogue["keyboard"]["rule"]),
    );
    let keys = &catalogue["keyboard"];
    let _ = write!(
        out,
        "\nA chord: {}\n\nNo document binds {}.\n\n{}\n\n{}\n",
        text(&keys["chord"]),
        list(&keys["safety_keys"]).join(", "),
        text(&keys["in_a_field"]),
        text(&keys["not_checked"]),
    );
    let names = &catalogue["names"];
    let _ = write!(
        out,
        "\n## Names, tools and icons\n\n- A view's `id`: {} {} Kept: {}. Reserved: {}.\n- A toolbar's `id`: {}\n- An arrangement's `tools`: {}.\n- A place's `icon`: {} Names: {}.\n",
        text(&names["view_id"]["rule"]),
        text(&names["view_id"]["kept_rule"]),
        list(&names["view_id"]["kept"]).join(", "),
        list(&names["reserved"]).join(", "),
        text(&names["toolbar_id"]["rule"]),
        list(&catalogue["tools"]).join(", "),
        text(&catalogue["icons"]["rule"]),
        list(&catalogue["icons"]["names"]).join(", "),
    );
    let all = catalogue["commands"].as_array().map_or(0, Vec::len);
    let told = catalogue["commands"].as_array().into_iter().flatten().filter(|command| command["does"].is_string()).count();
    let _ = write!(
        out,
        "\n## Commands\n\n{told} of {all} commands say what they do (`does` in the catalogue, from `{NOTES}`).\n\n| Command | Label | What it does | Arguments | Runs when | State | Keys (layer) | Office | Needs |\n|---|---|---|---|---|---|---|---|---|\n"
    );
    for command in catalogue["commands"].as_array().into_iter().flatten() {
        let args = match &command["args"] {
            Value::Null => String::new(),
            args => format!("`{}`", cell(&args.to_string())),
        };
        let keys: Vec<String> = command["chords"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|chord| format!("{} ({})", text(&chord["chord"]), text(&chord["layer"])))
            .collect();
        let needs = match &command["capability"] {
            Value::Null => String::new(),
            needs => needs.as_str().map(str::to_owned).unwrap_or_else(|| needs.to_string()),
        };
        let _ = writeln!(
            out,
            "| `{}` | {} | {} | {} | {} | {} | {} | {} | {} |",
            text(&command["id"]),
            cell(&text(&command["label"])),
            cell(&text(&command["does"])),
            args,
            cell(&text(&command["enabled_when"])),
            text(&command["state_binding"]),
            cell(&keys.join(", ")),
            list(&command["idMso"]).join(", "),
            cell(&needs),
        );
    }
    out.push_str("\n## Panels\n\n");
    for panel in list(&catalogue["panels"]) {
        let _ = writeln!(out, "- `{panel}`");
    }
    out.push_str("\n## Refusals\n\nEach is a shipped example with members set, and what `dnacalc skin validate` says of it. \
                  The schema alone refuses the ones marked so.\n\n| Case | Of | Path | Reason | Schema alone |\n|---|---|---|---|---|\n");
    for refusal in catalogue["refusals"].as_array().into_iter().flatten() {
        let alone = match &refusal["schema_refuses"] {
            Value::Null => "accepts".to_owned(),
            found => format!("refuses at `{}`", text(&found["path"])),
        };
        let _ = writeln!(
            out,
            "| {}{} | `{}` | `{}` | {} | {alone} |",
            cell(&text(&refusal["why"])),
            if refusal["needs_workbook"] == json!(true) { " (with a workbook)" } else { "" },
            text(&refusal["of"]),
            text(&refusal["path"]),
            cell(&text(&refusal["reason"])),
        );
    }
    out
}

/// The files as they should be, by path.
fn files(reference: &Reference) -> Vec<(String, String)> {
    let mut files: Vec<(String, String)> =
        reference.schemas.iter().map(|(kind, schema)| (format!("{GUIDE}/schemas/{}", kind.file), pretty(schema))).collect();
    files.extend(starters().into_iter().map(|(path, view)| (path, pretty(&view))));
    files.push((CATALOGUE.to_owned(), catalogue_text(&reference.catalogue)));
    files.push((INDEX.to_owned(), render(reference)));
    files
}

/// Everything wrong: findings of the reference itself and committed files that differ.
pub fn check(root: &Path) -> Result<Vec<String>, String> {
    let reference = reference(root)?;
    let mut out = reference.findings.clone();
    for (path, text) in files(&reference) {
        let committed = fs::read_to_string(root.join(&path)).unwrap_or_default();
        if committed.replace("\r\n", "\n") != text {
            out.push(format!("{path} differs from the definitions: run `cargo xtask skin-reference --write`"));
        }
    }
    Ok(out)
}

pub fn run(raw: &[String]) -> ExitCode {
    if raw.len() > 1 || raw.iter().any(|arg| !["--check", "--write"].contains(&arg.as_str())) {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    }
    let write = raw.iter().any(|arg| arg == "--write");
    let result = (|| -> Result<bool, String> {
        let cwd = std::env::current_dir().map_err(|error| error.to_string())?;
        let workspace = crate::cargo::Workspace::load(&cwd)?;
        let root = &workspace.root;
        if write {
            let reference = reference(root)?;
            if !reference.findings.is_empty() {
                reference.findings.iter().for_each(|finding| eprintln!("xtask skin-reference: {finding}"));
                return Ok(false);
            }
            for (path, text) in files(&reference) {
                let path = root.join(path);
                if let Some(folder) = path.parent() {
                    fs::create_dir_all(folder).map_err(|error| error.to_string())?;
                }
                fs::write(&path, text).map_err(|error| format!("cannot write {}: {error}", path.display()))?;
            }
            println!(
                "xtask skin-reference: wrote {} schemas, {CATALOGUE} and {INDEX}",
                reference.schemas.len()
            );
            return Ok(true);
        }
        let findings = check(root)?;
        findings.iter().for_each(|finding| eprintln!("xtask skin-reference: {finding}"));
        if findings.is_empty() {
            println!("xtask skin-reference: the schemas and the catalogue are what the definitions give");
        }
        Ok(findings.is_empty())
    })();
    match result {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        Err(error) => {
            eprintln!("xtask skin-reference: {error}");
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests;
