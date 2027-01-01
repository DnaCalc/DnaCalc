use calc_host::{CalcMode, HostOptions, HostSession, MemorySource, OpenPolicy};
use calc_skin::{Origin, WorkbookPort, WritePolicy, query, query::Query};
use dna_skin_runtime::blocks::Fault;
use dna_skin_runtime::client::PAGE_BUDGET;
use dna_skin_runtime::skin;
use dna_skin_runtime::view::Installed;
use std::sync::Arc;

use crate::{Failure, fail};

/// What a full installation has registered. A test in dna-shell writes this file from the running window.
pub(crate) fn installed() -> Installed {
    Installed::from_json(include_str!("../data/installation.json")).expect("the exported installation reads")
}

const USAGE: &str = "usage: dnacalc skin validate <manifest.json> [--workbook <file>] [--views <view.json>...] [--json] | dnacalc skin blocks [--json] \
                     | dnacalc skin catalogue | dnacalc skin schema <name> | dnacalc skin anchors <book> [--json] \
                     | dnacalc skin bind <book> <address>... --out <file> [--json]";

/// The catalogue and the schemas `cargo xtask skin-reference` writes. They are data: the command line links no
/// renderer to print or apply them.
const CATALOGUE: &str = include_str!("../../../docs/guide/skinning/catalogue.json");
const SCHEMAS: [(&str, &str); 5] = [
    ("dna.view/1", include_str!("../../../docs/guide/skinning/schemas/dna.view-1.schema.json")),
    ("dna.arrangement/1", include_str!("../../../docs/guide/skinning/schemas/dna.arrangement-1.schema.json")),
    ("dna.skin/1", include_str!("../../../docs/guide/skinning/schemas/dna.skin-1.schema.json")),
    ("dna.page/1", include_str!("../../../docs/guide/skinning/schemas/dna.page-1.schema.json")),
    ("dna.deployment/1", include_str!("../../../docs/guide/skinning/schemas/dna.deployment-1.schema.json")),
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
    if let [subcommand, book, rest @ ..] = args
        && (subcommand == "bind" || subcommand == "anchors")
    {
        return anchors(book, rest, subcommand == "bind");
    }
    let [subcommand, path, options @ ..] = args else {
        return Err(fail(USAGE));
    };
    if subcommand != "validate" {
        return Err(fail(format!("Unknown skin command {subcommand}")));
    }
    let mut options = options.iter();
    let mut workbook = None;
    let mut views: Option<Vec<&String>> = None;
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
            // The view documents an arrangement is to be installed with: every file up to the next option.
            "--views" if views.is_none() => {
                let mut files = Vec::new();
                while let Some(file) = options.clone().next().filter(|name| !name.starts_with("--")) {
                    files.push(file);
                    options.next();
                }
                if files.is_empty() {
                    return Err(fail("--views needs at least one view file"));
                }
                views = Some(files);
            }
            _ => return Err(fail(format!("Unknown skin option {option}"))),
        }
    }
    let source = std::fs::read_to_string(path).map_err(|error| fail(format!("{path}: {error}")))?;
    // An installation's deployment is checked whole: its arrangement and every view it brings.
    if serde_json::from_str::<serde_json::Value>(&source).ok().and_then(|document| document.get("schema")?.as_str().map(|name| name == "dna.deployment/1"))
        == Some(true)
    {
        if workbook.is_some() || views.is_some() {
            return Err(fail("A deployment brings its own views and names no workbook: --workbook and --views do not go with it"));
        }
        let deployment =
            dna_skin_runtime::workspace::deployment_faults(&source, installed().known()).map_err(|faults| refused(path, &faults))?;
        return Ok(serde_json::json!({
            "schema": "dna.deployment/1",
            "valid": true,
            "revision": deployment.revision,
            "locked": deployment.locked,
            "arrangement": deployment.arrangement.as_ref().map(|arrangement| arrangement.id.clone()),
            "bundled_views": deployment.bundled_views.iter().map(|view| view.id.0.clone()).collect::<Vec<_>>(),
        }));
    }
    let valid = skin::faults_in(&source, installed().known()).map_err(|faults| refused(path, &faults))?;
    let mut views_checked = None;
    if let Some(files) = views {
        let skin::Document::Arrangement(arrangement) = &valid.document else {
            return Err(fail(format!("--views goes with an arrangement, and {path} is not one")));
        };
        // Each file must itself be a view that opens; its id is what the arrangement may name.
        let mut given = Vec::new();
        for file in files {
            let source = std::fs::read_to_string(file).map_err(|error| fail(format!("{file}: {error}")))?;
            match skin::faults_in(&source, installed().known()).map_err(|faults| refused(file, &faults))?.document {
                skin::Document::View(view) => given.push(view.id.0.clone()),
                _ => return Err(fail(format!("{file}: --views takes view documents (dna.view/1)"))),
            }
        }
        let faults: Vec<Fault> = arrangement.views.iter().enumerate()
            .filter(|(_, view)| !calc_skin::Arrangement::BUILT_IN.contains(&view.0.as_str()) && !given.contains(&view.0))
            .map(|(index, view)| Fault {
                path: format!("views[{index}]"),
                reason: format!("There is no view {}: DNA Calc's own are {}, and the files give {}", view.0,
                    calc_skin::Arrangement::BUILT_IN.join(", "), given.join(", ")),
            })
            .collect();
        if !faults.is_empty() {
            return Err(refused(path, &faults));
        }
        views_checked = Some(arrangement.views.len());
    }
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
        let sheets: Vec<String> = session.host().sheets().iter().map(|sheet| sheet.name().text().to_string_lossy()).collect();
        let host = calc_skin_host::SkinHost::with_read_only(session, true);
        let port = host.connect(Origin::Automation, WritePolicy::Look);
        // Every binding is checked, so one run names all there is to change.
        let mut faults = skin::unbound(&valid.document, &port)
            .map_err(|reason| fail(format!("{book}: {}", dna_skin_runtime::client::refusal_text(reason))))?;
        // A worksheet a view fixes its grid to must be in the workbook.
        if let skin::Document::View(view) = &valid.document {
            for (at, block) in view.blocks() {
                if let Some(sheet) = block.props.get("sheet").and_then(|sheet| sheet.as_str()).filter(|_| block.block == "grid")
                    && !sheets.iter().any(|known| known.eq_ignore_ascii_case(sheet))
                {
                    faults.push(Fault { path: format!("{at}.props.sheet"), reason: format!("The workbook has no sheet called {sheet}: it has {}", sheets.join(", ")) });
                }
            }
        }
        if !faults.is_empty() {
            return Err(refused(path, &faults));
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
        "views_checked": views_checked,
    }))
}

/// `skin anchors` lists what a workbook's cells and ranges are bound under. `skin bind` gives each address an
/// anchor (the one it has, or the lowest free one), saves the workbook with `--out`, and prints each as the
/// `bind` value a page part or a view takes. An anchor is the workbook's own name for a source: it follows the
/// cells when rows move, and a document that names it reads and writes only there.
fn anchors(book: &str, rest: &[String], bind: bool) -> Result<serde_json::Value, Failure> {
    use calc_skin::{AddressBook, AnchorId, Batch, Change, NameScope, Notation, PresentationChange, SourceRef};
    use calc_skin::grid::Sheet;
    let mut addresses = Vec::new();
    let mut out = None;
    let mut options = rest.iter();
    while let Some(option) = options.next() {
        match option.as_str() {
            "--json" => {}
            "--out" if bind && out.is_none() => {
                out = Some(options.next().filter(|name| !name.starts_with("--")).ok_or_else(|| fail("--out needs a file"))?);
            }
            option if option.starts_with("--") => return Err(fail(format!("Unknown skin option {option}"))),
            address if bind => addresses.push(address.to_owned()),
            other => return Err(fail(format!("skin anchors takes a workbook alone, not {other}"))),
        }
    }
    if bind && addresses.is_empty() {
        return Err(fail("skin bind needs at least one address, such as Loan!B2 or Loan!A9:D20"));
    }
    let out = match (bind, out) {
        (true, None) => return Err(fail("skin bind writes a workbook: name it with --out <file> (it may be the same file)")),
        (_, out) => out,
    };
    let bytes = std::fs::read(book).map_err(|error| fail(format!("{book}: {error}")))?;
    // The workbook is saved again, so it opens as it was saved: its own calculation mode stays, and the results that
    // are in the file, also where Excel calculates a manual workbook before it saves.
    let session = HostSession::open(Arc::new(MemorySource::new(bytes)), &OpenPolicy::default(), HostOptions { calculate_before_save: Some(false), ..HostOptions::default() })
        .map_err(|error| fail(format!("{book}: {error}")))?;
    let names = AddressBook {
        sheets: session.host().sheets().iter().map(|sheet| (Sheet::of(sheet.id()), sheet.name().text().to_string_lossy())).collect(),
        names: session.host().defined_names().iter().map(|name| (match name.scope {
            calc_host::NameScope::Workbook => NameScope::Workbook,
            calc_host::NameScope::Sheet(sheet) => NameScope::Sheet(Sheet::of(sheet)),
        }, name.name.clone())).collect(),
        ..AddressBook::default()
    };
    let host = calc_skin_host::SkinHost::with_read_only(session, !bind);
    let port = host.connect(Origin::Automation, if bind { WritePolicy::Commit } else { WritePolicy::Look });
    let refused = |what: &str, reason| fail(format!("{what}: {}", dna_skin_runtime::client::refusal_text(reason)));
    let held = || -> Result<Vec<query::AnchorFacts>, Failure> {
        let part = port.ask(query::ViewPartOf.request(), PAGE_BUDGET).and_then(query::ViewPartOf::decode)
            .map_err(|reason| refused(book, reason))?;
        Ok(part.body.anchors)
    };
    let mut known = held()?;
    let mut bound = Vec::new();
    for (index, address) in addresses.iter().enumerate() {
        let source = SourceRef::parse(address, Notation::A1, &names)
            .map_err(|error| fail(format!("{address}: not a cell, a range or a name of this workbook ({error:?}). Write the sheet with it, as in Loan!B2")))?;
        let anchor = match known.iter().find(|anchor| anchor.source.as_ref() == Some(&source)) {
            Some(anchor) => anchor.id,
            None => {
                let free = (1u128..).filter_map(std::num::NonZeroU128::new).map(AnchorId)
                    .find(|id| known.iter().all(|anchor| anchor.id != *id)).expect("fewer anchors than identifiers");
                let batch = Batch {
                    id: (index + 1).to_string(), workbook: None, base: None, expects: Vec::new(), selection_seq: None,
                    label: None, changes: vec![Change::Presentation(PresentationChange::Bind { anchor: free, source: source.clone() })],
                };
                port.commit(batch).map_err(|reason| refused(address, reason))?;
                known = held()?;
                free
            }
        };
        let address = source.display(&names).unwrap_or_else(|| address.clone());
        // The pair is what a document writes: it must resolve as written.
        let pair = calc_skin::Bound { anchor, address: address.clone() };
        port.ask(query::ResolveBound { bound: pair.clone() }.request(), PAGE_BUDGET)
            .and_then(query::ResolveBound::decode)
            .map_err(|reason| refused(&address, reason))?;
        bound.push(serde_json::json!({ "bind": pair }));
    }
    let listed: Vec<serde_json::Value> = known.iter().map(|anchor| {
        let address = anchor.source.as_ref().and_then(|source| source.display(&names));
        serde_json::json!({ "anchor": anchor.id, "address": address })
    }).collect();
    let mut report = serde_json::json!({ "book": book, "anchors": listed });
    if let Some(out) = out {
        let written = host.with_session(calc_skin::SelectionCause::Open, |session| crate::session::saved(session, book, out))?;
        report["bound"] = serde_json::json!(bound);
        report["saved"] = written;
    }
    Ok(report)
}
