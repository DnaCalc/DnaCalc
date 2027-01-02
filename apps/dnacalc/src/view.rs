//! The views that a workbook keeps: its boards, What-if models and maps. `view list` prints them and `view set` puts one
//! in, so that a script or an agent can set up a board in a file. What a document holds is the view's own; the guide to
//! the views says it for the Board.

use crate::{Failure, fail};
use calc_host::{HostOptions, HostSession, MemorySource, OpenPolicy};
use calc_skin::{Batch, Change, DocId, Origin, PresentationChange, ViewId, WorkbookPort, WritePolicy, query, query::Query};
use dna_skin_runtime::client::{PAGE_BUDGET, refusal_text};
use serde_json::{Map, Value, json};
use std::num::NonZeroU128;
use std::sync::Arc;

const USAGE: &str = "usage: dnacalc view list <book> [--json] | dnacalc view set <book> <view.json> --out <file> [--json]";
/// The views whose documents hold choices alone. A Notebook owns worksheets, and only the view itself makes those.
const VIEWS: [&str; 3] = ["board", "map", "what-if"];

pub(crate) fn run(args: &[String]) -> Result<Value, Failure> {
    let (mut given, mut out, mut options) = (Vec::new(), None, args.iter());
    while let Some(option) = options.next() {
        match option.as_str() {
            "--json" => {}
            "--out" if out.is_none() => out = Some(options.next().filter(|name| !name.starts_with("--")).ok_or_else(|| fail("--out needs a file"))?),
            option if option.starts_with("--") => return Err(fail(format!("Unknown view option {option}"))),
            word => given.push(word),
        }
    }
    let (book, set) = match (&given[..], out) {
        (["list", book], None) => (*book, None),
        (["set", book, file], Some(out)) => (*book, Some((read(file)?, out))),
        (["set", ..], None) => return Err(fail("view set writes a workbook: name it with --out <file> (it may be the same file)")),
        _ => return Err(fail(USAGE)),
    };
    let bytes = std::fs::read(book).map_err(|error| fail(format!("{book}: {error}")))?;
    let session = HostSession::open(Arc::new(MemorySource::new(bytes)), &OpenPolicy::default(), HostOptions { calculate_before_save: Some(false), ..HostOptions::default() })
        .map_err(|error| fail(format!("{book}: {error}")))?;
    let host = calc_skin_host::SkinHost::with_read_only(session, set.is_none());
    let port = host.connect(Origin::Automation, if set.is_some() { WritePolicy::Commit } else { WritePolicy::Look });
    let part = || port.ask(query::ViewPartOf.request(), PAGE_BUDGET).and_then(query::ViewPartOf::decode).map_err(|reason| fail(format!("{book}: {}", refusal_text(reason))));
    let listed = |part: &query::ViewPartFacts| -> Vec<Value> {
        part.documents.iter().filter(|doc| doc.sheet.is_none()).map(|doc| json!({ "view": doc.view, "name": doc.body.get("name"), "body": doc.body })).collect()
    };
    let held = part()?;
    let mut report = json!({ "book": book });
    if let Some((view, out)) = set {
        if held.body.opaque {
            return Err(fail(format!("{book}: its views were written by a later version of DNA Calc, so they are left as they are")));
        }
        let own = |doc: &&query::ViewDocumentFacts| doc.view.0 == view.view && doc.sheet.is_none() && doc.body.get("name").and_then(Value::as_str) == view.name.as_deref();
        let change = match held.body.documents.iter().find(own) {
            Some(doc) => PresentationChange::PatchDoc { doc: doc.id, expect_view_rev: held.stamp.view, body: view.body },
            None => {
                let used = held.body.documents.iter().map(|doc| doc.id.0.get()).chain(held.body.anchors.iter().map(|anchor| anchor.id.0.get())).max().unwrap_or(0);
                let free = NonZeroU128::new(used.saturating_add(1)).expect("one more than a number");
                PresentationChange::CreateDoc { doc: DocId(free), expect_view_rev: Some(held.stamp.view), view: ViewId(view.view), sheet: None, schema: 1, body: view.body }
            }
        };
        let batch = Batch { id: "1".into(), workbook: None, base: None, expects: Vec::new(), selection_seq: None, label: None, changes: vec![Change::Presentation(change)] };
        port.commit(batch).map_err(|reason| fail(format!("{book}: {}", refusal_text(reason))))?;
        report["saved"] = host.with_session(calc_skin::SelectionCause::Open, |session| crate::session::saved(session, book, out))?;
    }
    report["views"] = Value::Array(listed(&part()?.body));
    Ok(report)
}

struct Given { view: String, name: Option<String>, body: Value }

/// The file as it was written: the view, the name that its list shows, and what the view keeps.
fn read(file: &str) -> Result<Given, Failure> {
    let text = std::fs::read_to_string(file).map_err(|error| fail(format!("{file}: {error}")))?;
    let mut all: Map<String, Value> = serde_json::from_str(&text).map_err(|error| fail(format!("{file}: {error}")))?;
    let view = all.remove("view").and_then(|view| view.as_str().map(str::to_owned)).filter(|view| VIEWS.contains(&view.as_str()))
        .ok_or_else(|| fail(format!("{file}: \"view\" must be one of {}", VIEWS.join(", "))))?;
    let name = all.remove("name").and_then(|name| name.as_str().map(|name| name.trim().to_owned())).filter(|name| !name.is_empty());
    let Some(Value::Object(mut body)) = all.remove("body") else { return Err(fail(format!("{file}: \"body\" must be an object with what the view keeps"))) };
    if let Some(other) = all.keys().next() {
        return Err(fail(format!("{file}: unknown member \"{other}\"; a view has view, name and body")));
    }
    body.remove("name");
    if let Some(name) = &name {
        body.insert("name".into(), name.clone().into());
    }
    Ok(Given { view, name, body: Value::Object(body) })
}
