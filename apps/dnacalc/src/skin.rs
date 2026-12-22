use calc_host::{CalcMode, HostOptions, HostSession, MemorySource, OpenPolicy};
use calc_skin::{Origin, WorkbookPort, WritePolicy, query, query::Query};
use dna_skin_runtime::blocks::Fault;
use dna_skin_runtime::client::PAGE_BUDGET;
use dna_skin_runtime::skin;
use dna_skin_runtime::view::Installed;
use std::sync::Arc;

use crate::{Failure, fail};

/// What a full installation has registered. A test in dna-shell writes this file from the running window.
fn installed() -> Installed {
    Installed::from_json(include_str!("../data/installation.json")).expect("the exported installation reads")
}

const USAGE: &str = "usage: dnacalc skin validate <manifest.json> [--workbook <file>] [--json] | dnacalc skin blocks [--json] \
                     | dnacalc skin catalogue | dnacalc skin schema <name>";

/// The catalogue and the schemas `cargo xtask skin-reference` writes. They are data: the command line links no
/// renderer to print or apply them.
const CATALOGUE: &str = include_str!("../../../docs/guide/skinning/catalogue.json");
const SCHEMAS: [(&str, &str); 4] = [
    ("dna.view/1", include_str!("../../../docs/guide/skinning/schemas/dna.view-1.schema.json")),
    ("dna.arrangement/1", include_str!("../../../docs/guide/skinning/schemas/dna.arrangement-1.schema.json")),
    ("dna.skin/1", include_str!("../../../docs/guide/skinning/schemas/dna.skin-1.schema.json")),
    ("dna.page/1", include_str!("../../../docs/guide/skinning/schemas/dna.page-1.schema.json")),
];

/// A refused document: every fault on its own line as `path · reason`, and the same as data for `--json`.
fn refused(path: &str, faults: &[Fault]) -> Failure {
    let said: Vec<String> = faults.iter().map(|fault| if fault.path.is_empty() { fault.reason.clone() } else { fault.to_string() }).collect();
    Failure { faults: Some(serde_json::json!(faults)), ..fail(format!("{path}: {}", said.join("\n"))) }
}

pub(crate) fn validate(args: &[String]) -> Result<serde_json::Value, Failure> {
    if let [subcommand, options @ ..] = args
        && subcommand == "blocks"
    {
        if let Some(option) = options.iter().find(|option| *option != "--json") {
            return Err(fail(format!("Unknown skin option {option}")));
        }
        let blocks: Vec<_> = installed().blocks.iter().cloned().collect();
        return Ok(serde_json::json!({ "blocks": blocks }));
    }
    if let [subcommand, options @ ..] = args
        && subcommand == "catalogue"
    {
        if let Some(option) = options.iter().find(|option| *option != "--json") {
            return Err(fail(format!("Unknown skin option {option}")));
        }
        return serde_json::from_str(CATALOGUE).map_err(|error| fail(format!("the catalogue does not read: {error}")));
    }
    if let [subcommand, name, options @ ..] = args
        && subcommand == "schema"
    {
        if let Some(option) = options.iter().find(|option| *option != "--json") {
            return Err(fail(format!("Unknown skin option {option}")));
        }
        let Some((_, schema)) = SCHEMAS.iter().find(|(known, _)| known == name) else {
            let known: Vec<&str> = SCHEMAS.iter().map(|(known, _)| *known).collect();
            return Err(fail(format!("Unknown schema {name}: there are {}", known.join(", "))));
        };
        return serde_json::from_str(schema).map_err(|error| fail(format!("the schema does not read: {error}")));
    }
    let [subcommand, path, options @ ..] = args else {
        return Err(fail(USAGE));
    };
    if subcommand != "validate" {
        return Err(fail(format!("Unknown skin command {subcommand}")));
    }
    let mut options = options.iter();
    let mut workbook = None;
    while let Some(option) = options.next() {
        match option.as_str() {
            "--json" => {}
            "--workbook" if workbook.is_none() => {
                workbook = Some(
                    options
                        .next()
                        .filter(|name| !name.starts_with("--"))
                        .ok_or_else(|| fail("--workbook needs a file"))?,
                );
            }
            _ => return Err(fail(format!("Unknown skin option {option}"))),
        }
    }
    let source = std::fs::read_to_string(path).map_err(|error| fail(format!("{path}: {error}")))?;
    let valid = skin::faults_in(&source, installed().known()).map_err(|faults| refused(path, &faults))?;
    let bindings = skin::bindings(&valid.document);
    if let Some(book) = workbook {
        let bytes = std::fs::read(book).map_err(|error| fail(format!("{book}: {error}")))?;
        let session = HostSession::open(
            Arc::new(MemorySource::new(bytes)),
            &OpenPolicy::default(),
            HostOptions {
                calc_mode: Some(CalcMode::Manual),
                ..HostOptions::default()
            },
        )
        .map_err(|error| fail(format!("{book}: {error}")))?;
        let host = calc_skin_host::SkinHost::with_read_only(session, true);
        let port = host.connect(Origin::Automation, WritePolicy::Look);
        for (at, bound) in &bindings {
            let request = query::ResolveBound {
                bound: (*bound).clone(),
            };
            let unresolved = |reason: String| {
                let fault = Fault { path: at.clone(), reason: format!("{}: {reason}", bound.address) };
                Failure { faults: Some(serde_json::json!([fault])), ..fail(fault.to_string()) }
            };
            let resolved = port
                .ask(request.request(), PAGE_BUDGET)
                .and_then(query::ResolveBound::decode)
                .map_err(|reason| unresolved(dna_skin_runtime::client::refusal_text(reason)))?;
            if let calc_skin::Coverage::Partial { .. } = resolved.coverage {
                return Err(unresolved("source resolution was incomplete".into()));
            }
        }
    }
    let schema = match &valid.document {
        skin::Document::Skin(_) => "dna.skin/1",
        skin::Document::Page(_) => "dna.page/1",
        skin::Document::Arrangement(_) => "dna.arrangement/1",
        skin::Document::View(_) => "dna.view/1",
    };
    // A view comes back as it was read, so what a tool wrote can be compared with what will open.
    let document = match &valid.document {
        skin::Document::View(view) => serde_json::to_value(view).map_err(|error| fail(error.to_string()))?,
        _ => serde_json::Value::Null,
    };
    Ok(serde_json::json!({
        "schema": schema,
        "valid": true,
        "document": document,
        "theme": valid.theme.map(|theme| theme.id()),
        "density": valid.density.map(|density| density.id()),
        "formula_font_px": valid.formula_size_px,
        "colour_overrides": valid.colours,
        "contrast_pairs": valid.contrast_pairs,
        "bindings": bindings.len(),
        "bindings_checked": workbook.is_some().then_some(bindings.len()),
    }))
}
