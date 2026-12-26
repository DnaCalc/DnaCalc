//! What an agent can do at the door: look, read, offer changes, and talk with the person.
use super::What;
use crate::{SkinHost, query as serve};
use calc_skin::address::{address, quoted_sheet};
use calc_skin::grid::{Area, Key, Sheet};
use calc_skin::query::{self, Query};
use calc_skin::{
    Batch, Budget, Change, Coverage, Interest, ModelChange, ModelPropertyDiff, NameChange, NameScope, Notation, Operation, Preview, PreviewDepth,
    Proposal, ProposalId, ProposalStatus, ProposalUnit, Refusal, SourceRef, UnitId, WorkbookPort,
};
use serde_json::{Value, json};

/// What one question may cost.
const BUDGET: Budget = Budget { cells: 65_536, nodes: 65_536, edges: 65_536, bytes: 8 * 1024 * 1024, millis: 1_000 };
/// Cells in one answer.
const CELLS: usize = 2_000;
const CHANGES: usize = 500;
/// The most VBA code in one answer, in bytes.
const CODE: usize = 256 * 1024;
/// Proposals that may wait for the person at once.
const WAITING: usize = 20;
/// Agent programs end a tool that takes a minute.
const LONGEST_WAIT: u64 = 50;

pub(super) enum Outcome {
    Said(Value),
    Refused(String),
    Later(u64),
    Unknown,
}

pub(super) fn list() -> Value {
    let read_only = json!({ "readOnlyHint": true, "openWorldHint": false });
    let range = "A range with its sheet, such as Sheet1!A1:D20, or a defined name. Without a sheet it is on the active one.";
    json!([
        {
            "name": "look_at_workbook",
            "title": "Look at the workbook",
            "description": "The workbook's name, sheets with their used range, defined names, what the person has selected, and proposals that wait for them.",
            "inputSchema": { "type": "object", "properties": {}, "additionalProperties": false },
            "annotations": read_only,
        },
        {
            "name": "read_cells",
            "title": "Read cells",
            "description": "Every cell of a range that holds something: what was entered, formula included, and the text it shows.",
            "inputSchema": {
                "type": "object",
                "properties": { "range": { "type": "string", "description": range } },
                "required": ["range"], "additionalProperties": false,
            },
            "annotations": read_only,
        },
        {
            "name": "read_macros",
            "title": "Read the workbook's macros",
            "description": "The workbook's VBA. Without module: every module with its line count and procedures, and the macro security level the person chose. With module: that module's code. Nothing runs, and this cannot change code.",
            "inputSchema": {
                "type": "object",
                "properties": { "module": { "type": "string", "description": "A module's name, such as Module1, ThisWorkbook or Sheet1." } },
                "additionalProperties": false,
            },
            "annotations": read_only,
        },
        {
            "name": "propose_changes",
            "title": "Propose changes",
            "description": "Puts one proposal in front of the person. Nothing is written until they accept it. The answer holds what it would write and which results would change. Changes happen in order, as one step in the workbook's history; a new sheet and a number format are steps of their own.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "why": { "type": "string", "description": "One plain sentence for the person: what this does and why." },
                    "changes": {
                        "type": "array", "minItems": 1, "maxItems": CHANGES,
                        "items": {
                            "type": "object",
                            "description": "Give one of enter, clear, number_format, define_name, add_sheet or rename_sheet.",
                            "properties": {
                                "range": { "type": "string", "description": range },
                                "enter": { "type": "string", "description": "What a person would type: =B2*1.15, 1200, 15%, Rent. In a range of several cells, a formula's relative references are for the first cell and follow in the others." },
                                "clear": { "type": "boolean", "description": "Empty the range." },
                                "number_format": { "type": "string", "description": "How the range's numbers look, as Excel's Custom format codes: 0.0%, #,##0.00, yyyy-mm-dd, General. The values stay as they are, so a share as a percentage is =B2/B5 with 0.0%." },
                                "define_name": { "type": "string", "description": "A name for the range, such as TaxRate." },
                                "add_sheet": { "type": "string", "description": "The name of a new sheet, as the first change. Later changes of the same proposal can fill it." },
                                "rename_sheet": { "type": "string", "description": "The sheet to rename; give its new name in to." },
                                "to": { "type": "string" },
                            },
                            "additionalProperties": false,
                        },
                    },
                },
                "required": ["why", "changes"], "additionalProperties": false,
            },
            "annotations": { "readOnlyHint": false, "destructiveHint": false, "openWorldHint": false },
        },
        {
            "name": "say",
            "title": "Say something to the person",
            "description": "Writes one message in the workbook's chat. Plain text.",
            "inputSchema": {
                "type": "object", "properties": { "text": { "type": "string" } },
                "required": ["text"], "additionalProperties": false,
            },
            "annotations": { "readOnlyHint": false, "destructiveHint": false, "openWorldHint": false },
        },
        {
            "name": "wait_for_message",
            "title": "Wait for the person",
            "description": "Waits until the person writes in the workbook's chat or decides about a proposal, and returns what is new. When nothing came, call it again to go on listening.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "seconds": { "type": "integer", "minimum": 0, "maximum": LONGEST_WAIT, "description": "The longest wait. 45 without it." },
                    "after": { "type": "integer", "minimum": 0, "description": "Return what came after this number again. Without it, what you have not been given yet." },
                },
                "additionalProperties": false,
            },
            "annotations": read_only,
        },
    ])
}

pub(super) fn call(host: &SkinHost, name: &str, arguments: &Value, last: bool) -> Outcome {
    let done = |result: Result<Value, String>| result.map_or_else(Outcome::Refused, Outcome::Said);
    if name != "wait_for_message" {
        host.listening(false);
    }
    match name {
        "look_at_workbook" => done(look(host)),
        "read_cells" => done(read(host, arguments)),
        "read_macros" => done(macros(host, arguments)),
        "propose_changes" => done(propose(host, arguments)),
        "say" => done(host.agent_port("chat").run(Operation::Say { text: arguments["text"].as_str().unwrap_or_default().into() })
            .map(|_| json!({ "said": true })).map_err(refused)),
        "wait_for_message" => wait(host, arguments, last),
        _ => Outcome::Unknown,
    }
}

fn refused(reason: Refusal) -> String {
    match reason {
        Refusal::Excel { reason } | Refusal::Invalid { reason } | Refusal::Validation { reason, .. }
        | Refusal::Transport(reason) | Refusal::Irreversible { reason } => reason,
        Refusal::Conflict { .. } | Refusal::StaleSelection => "The workbook changed. Read it again and make a new proposal.".into(),
        Refusal::ReadOnly => "This workbook is read-only.".into(),
        Refusal::Protected(_) => "The worksheet is protected.".into(),
        Refusal::OverBudget { .. } => "That is too much at once. Choose a smaller range.".into(),
        Refusal::NotModelled { what, .. } => format!("{what} is not available yet."),
        Refusal::PolicyRefused => "Only the person can do that.".into(),
        other => format!("{other:?}"),
    }
}

fn ask<Q: Query>(host: &SkinHost, question: Q) -> Result<calc_skin::Answer<Q::Answer>, String> {
    host.agent_port("reading").ask(question.request(), BUDGET).and_then(Q::decode).map_err(refused)
}

fn cell_text(at: Key) -> String {
    address(at.2, at.3)
}

fn area_text(area: Area) -> String {
    if area.0 == area.1 { cell_text(area.0) } else { format!("{}:{}", cell_text(area.0), cell_text(area.1)) }
}

fn sheet_text(host: &SkinHost, sheet: Sheet) -> String {
    let state = host.state.borrow();
    serve::address_book(&state).sheets.into_iter().find(|(own, _)| *own == sheet).map_or_else(String::new, |(_, name)| quoted_sheet(&name))
}

fn look(host: &SkinHost) -> Result<Value, String> {
    let book = ask(host, query::Summary)?.body;
    let census = ask(host, query::CensusOf { scope: SourceRef::Workbook })?.body;
    let (names, selection, waiting) = {
        let state = host.state.borrow();
        let waiting: Vec<_> = state.proposals.values().filter(|staged| staged.review.units.iter().any(|unit| unit.status == ProposalStatus::Pending))
            .map(|staged| json!({ "proposal": staged.review.id.0, "why": staged.review.intent })).collect();
        (serve::address_book(&state).names, state.selection(), waiting)
    };
    let sheets: Vec<_> = book.sheets.iter().map(|sheet| {
        let counted = census.sheets.iter().find(|counted| counted.sheet == sheet.sheet);
        json!({
            "name": sheet.name, "visible": sheet.visible, "worksheet": sheet.worksheet,
            "used": counted.and_then(|counted| counted.used).map(area_text),
            "formulas": counted.map(|counted| counted.formulas), "errors": counted.map(|counted| counted.errors.clone()),
        })
    }).collect();
    let names: Vec<_> = names.into_iter().map(|(scope, name)| match scope {
        NameScope::Sheet(sheet) => format!("{}!{name}", sheet_text(host, sheet)),
        NameScope::Workbook => name,
    }).collect();
    let selected = match (&selection.target, selection.active) {
        (SourceRef::Cells { sheet, areas }, _) => {
            let sheet = sheet_text(host, *sheet);
            Some(areas.iter().map(|area| format!("{sheet}!{}", area_text(*area))).collect::<Vec<_>>().join(","))
        }
        (_, Some(at)) => Some(format!("{}!{}", sheet_text(host, Sheet(at.0, at.1)), cell_text(at))),
        _ => None,
    };
    Ok(json!({ "workbook": book.name, "sheets": sheets, "names": names, "selected": selected, "proposals_waiting": waiting }))
}

/// The one area `text` names. `added` is the sheet the same proposal adds.
fn area(host: &SkinHost, text: Option<&str>, added: Option<&(Sheet, String)>) -> Result<(Sheet, Area), String> {
    let text = text.ok_or("Give a range, such as Sheet1!A1:D20.")?;
    let state = host.state.borrow();
    let mut book = serve::address_book(&state);
    book.sheets.extend(added.cloned());
    let source = SourceRef::parse(text, Notation::A1, &book)
        .map_err(|_| format!("There is no range {text} in this workbook."))?;
    if let (SourceRef::Cells { sheet, areas }, Some((new, _))) = (&source, added) && sheet == new {
        let [one] = areas.as_slice() else { return Err(format!("{text} is more than one range.")) };
        return Ok((*sheet, *one));
    }
    // A name stands for the range it was given, when that is all it says.
    let source = match source {
        SourceRef::Name { scope, name } => {
            let held = state.session();
            let same_scope = |own: &calc_doc_model::NameScope| match (own, &scope) {
                (calc_doc_model::NameScope::Workbook, NameScope::Workbook) => true,
                (calc_doc_model::NameScope::Sheet(own), NameScope::Sheet(asked)) => Sheet::of(*own) == *asked,
                _ => false,
            };
            held.host().defined_names().iter().find(|own| own.name == name && same_scope(&own.scope))
                .and_then(|own| SourceRef::parse(own.formula.trim_start_matches('='), Notation::A1, &book).ok())
                .filter(|source| matches!(source, SourceRef::Cells { .. }))
                .ok_or_else(|| format!("{text} is a name for something other than one range."))?
        }
        source => source,
    };
    let areas = serve::source_areas(&state, &source).map_err(refused)?;
    let [one] = areas.as_slice() else { return Err(format!("{text} is more than one range.")) };
    Ok((Sheet::of(one.sheet()), Area::of(*one)))
}

fn read(host: &SkinHost, arguments: &Value) -> Result<Value, String> {
    let (sheet, area) = area(host, arguments["range"].as_str(), None)?;
    // A whole sheet or column is its used part.
    let census = ask(host, query::CensusOf { scope: SourceRef::Cells { sheet, areas: vec![area] } })?.body;
    let name = sheet_text(host, sheet);
    let range = format!("{name}!{}", area_text(area));
    let Some(used) = census.sheets.into_iter().find_map(|counted| counted.used) else {
        return Ok(json!({ "range": range, "cells": [] }));
    };
    let answer = ask(host, query::Cells { interest: Interest::Area(used) })?;
    let filled: Vec<_> = answer.body.cells.iter().filter(|cell| !cell.input.is_empty() || !cell.text.is_empty()).collect();
    let mut result = json!({
        "range": range, "used": area_text(used),
        "cells": filled.iter().take(CELLS).map(|cell| {
            let mut one = json!({ "cell": cell_text(cell.at), "shows": cell.text });
            if cell.input != cell.text {
                one["entered"] = json!(cell.input);
            }
            one
        }).collect::<Vec<_>>(),
    });
    if filled.len() > CELLS {
        result["left_out"] = json!(filled.len() - CELLS);
    }
    if !matches!(answer.coverage, Coverage::Complete) {
        result["note"] = json!("The workbook is still calculating, or the range is too large to show whole. Read it again, or in parts.");
    }
    Ok(result)
}

/// The project's code as the VBA editor shows it. A project that is locked for viewing is refused, as Excel does.
fn macros(host: &SkinHost, arguments: &Value) -> Result<Value, String> {
    let state = host.state.borrow();
    let modules = {
        let session = state.session();
        calc_host_vba::file_module_sources(session.host()).map_err(|error| error.to_string())?
    };
    let level = state.macros.mode();
    let Some(wanted) = arguments["module"].as_str().map(str::trim).filter(|name| !name.is_empty()) else {
        let modules: Vec<_> = modules.iter().map(|(name, source)| {
            let code = calc_vba::debug::module_code(source);
            json!({ "module": name, "lines": code.lines().count(), "procedures": procedures(&code) })
        }).collect();
        let note = modules.is_empty().then_some("This workbook has no macros.");
        return Ok(json!({ "macro_security": format!("{level:?}"), "modules": modules, "note": note }));
    };
    let (name, source) = modules.into_iter().find(|(name, _)| name.eq_ignore_ascii_case(wanted))
        .ok_or_else(|| format!("There is no module {wanted}. read_macros without a module lists them."))?;
    let code = calc_vba::debug::module_code(&source);
    if code.len() > CODE {
        return Err(format!("{name} is too long to show here: {} lines.", code.lines().count()));
    }
    Ok(json!({ "module": name, "code": code }))
}

/// The procedures a module declares, each once, in the order of the code.
fn procedures(code: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for line in code.lines() {
        let mut words = line.split_whitespace().skip_while(|word| {
            ["Public", "Private", "Friend", "Static"].iter().any(|own| word.eq_ignore_ascii_case(own))
        });
        let kind = words.next().unwrap_or_default();
        if kind.eq_ignore_ascii_case("Property") {
            words.next();
        } else if !["Sub", "Function"].iter().any(|own| kind.eq_ignore_ascii_case(own)) {
            continue;
        }
        let name: String = words.next().unwrap_or_default().chars().take_while(|letter| letter.is_alphanumeric() || *letter == '_').collect();
        if !name.is_empty() && !found.contains(&name) {
            found.push(name);
        }
    }
    found
}

fn change(host: &SkinHost, asked: &Value, first: bool, added: &mut Option<(Sheet, String)>) -> Result<(ModelChange, Option<SourceRef>), String> {
    let text = |name: &str| asked[name].as_str().map(str::trim).filter(|text| !text.is_empty());
    let kinds = ["enter", "clear", "number_format", "define_name", "add_sheet", "rename_sheet"];
    if kinds.iter().filter(|kind| asked.get(**kind).is_some()).count() != 1 {
        return Err(format!("Each change needs exactly one of {}.", kinds.join(", ")));
    }
    if let Some(name) = text("add_sheet") {
        if !first {
            return Err("Add one sheet in a proposal, as its first change.".into());
        }
        let state = host.state.borrow();
        let id = state.session().prepare_worksheet_insert(name.into()).map_err(|error| refused(crate::batch::refusal(error)))?.0;
        let sheet = Sheet::of(id);
        *added = Some((sheet, name.into()));
        return Ok((ModelChange::InsertWorksheet { name: name.into(), sheet, hidden: false }, None));
    }
    if let Some(old) = text("rename_sheet") {
        let to = text("to").ok_or("Give the sheet's new name in to.")?;
        let state = host.state.borrow();
        let sheet = serve::address_book(&state).sheets.into_iter().find(|(_, name)| name.eq_ignore_ascii_case(old))
            .ok_or_else(|| format!("There is no sheet {old}."))?.0;
        return Ok((ModelChange::RenameSheet { sheet, name: to.into() }, Some(SourceRef::Sheet(sheet))));
    }
    let (sheet, area) = area(host, text("range"), added.as_ref())?;
    let new = added.as_ref().is_some_and(|(own, _)| *own == sheet);
    let source = (!new).then(|| SourceRef::Cells { sheet, areas: vec![area] });
    if let Some(name) = text("define_name") {
        let owner = added.as_ref().filter(|_| new).map_or_else(|| sheet_text(host, sheet), |(_, name)| quoted_sheet(name));
        let whole = format!("={owner}!{}", absolute(area));
        let change = NameChange::Define { name: name.into(), formula: whole, comment: None };
        return Ok((ModelChange::Name { scope: NameScope::Workbook, change }, None));
    }
    if asked["clear"].as_bool() == Some(true) {
        return Ok((ModelChange::ClearContents { areas: vec![area] }, source));
    }
    if asked.get("number_format").is_some() {
        let code = text("number_format").ok_or("Give a format code in number_format, such as 0.0%.")?;
        let format = calc_skin::CellFormatting { number_format: Some(code.into()), ..Default::default() };
        return Ok((ModelChange::FormatCells { areas: vec![area], format: Box::new(format) }, source));
    }
    let entry = asked["enter"].as_str().filter(|text| !text.is_empty()).ok_or("Use clear to empty cells.")?;
    Ok((if area.0 == area.1 {
        ModelChange::Enter { at: area.0, text: entry.into(), over: false }
    } else {
        ModelChange::EnterSelection { at: area.0, areas: vec![area], text: entry.into(), over: false }
    }, source))
}

fn absolute(area: Area) -> String {
    let one = |at: Key| format!("${}${}", calc_skin::address::column_letters(at.3), at.2);
    if area.0 == area.1 { one(area.0) } else { format!("{}:{}", one(area.0), one(area.1)) }
}

struct Step {
    alone: bool,
    label: String,
    changes: Vec<Change>,
    expects: Vec<SourceRef>,
}

fn propose(host: &SkinHost, arguments: &Value) -> Result<Value, String> {
    let why = arguments["why"].as_str().map(str::trim).filter(|why| !why.is_empty() && why.len() <= super::LINE)
        .ok_or("Say in why what the proposal does.")?;
    let asked = arguments["changes"].as_array().filter(|changes| (1..=CHANGES).contains(&changes.len()))
        .ok_or_else(|| format!("Give 1 to {CHANGES} changes."))?;
    // A new sheet and a cell format each stand alone in a step, which is prepared on the workbook the steps
    // before it leave. Other changes that follow each other share one.
    let mut steps: Vec<Step> = Vec::new();
    let mut added = None;
    for (at, one) in asked.iter().enumerate() {
        let (change, source) = change(host, one, at == 0, &mut added)?;
        let (alone, label) = match &change {
            ModelChange::InsertWorksheet { name, .. } => (true, format!("Add the sheet {name}")),
            ModelChange::FormatCells { format, .. } => {
                (true, format!("Number format {}", format.number_format.as_deref().unwrap_or_default()))
            }
            _ => (false, why.to_owned()),
        };
        if alone || steps.last().is_none_or(|step| step.alone) {
            steps.push(Step { alone, label, changes: Vec::new(), expects: Vec::new() });
        }
        let step = steps.last_mut().expect("a step");
        step.changes.push(Change::Model(change));
        step.expects.extend(source.filter(|source| !step.expects.contains(source)));
    }
    let id = {
        let mut state = host.state.borrow_mut();
        let waiting = state.proposals.values().filter(|staged| staged.review.units.iter().any(|unit| unit.status == ProposalStatus::Pending)).count();
        if waiting >= WAITING {
            return Err(format!("{WAITING} proposals already wait for the person. Wait until they decide."));
        }
        state.chat.proposals += 1;
        format!("chat-{}", state.chat.proposals)
    };
    let at = host.state.borrow().stamp();
    let mut units: Vec<ProposalUnit> = Vec::new();
    for (number, step) in steps.into_iter().enumerate() {
        units.push(ProposalUnit {
            id: UnitId(format!("step-{}", number + 1)),
            needs: units.last().map(|before| before.id.clone()).into_iter().collect(),
            batch: Batch {
                id: String::new(), workbook: Some(at.workbook), base: Some(at.model), expects: step.expects, selection_seq: None,
                label: Some(step.label), changes: step.changes,
            },
        });
    }
    let ids: Vec<_> = units.iter().map(|unit| unit.id.clone()).collect();
    host.agent_port(&id).run(Operation::Propose(Proposal { at, intent: why.into(), units })).map_err(refused)?;
    let look = |depth| crate::proposal::preview(&mut host.state.borrow_mut(), &ProposalId(id.clone()), &ids, depth).map_err(refused);
    let whole = look(PreviewDepth::WithEffects { budget: BUDGET }).ok().filter(|preview| preview.refusal.is_none());
    let note = whole.is_none().then_some("The results are known only after the person accepts.");
    // The person sees the proposal by now, also when there is no preview of it.
    let mut result = match whole.map_or_else(|| look(PreviewDepth::WritesOnly), Ok) {
        Ok(preview) => shown(host, preview, added.as_ref()),
        Err(why) => json!({ "preview": format!("Not available: {why}") }),
    };
    result["proposal"] = json!(id);
    result["status"] = json!("Waiting for the person. wait_for_message tells you what they decide.");
    if let Some(note) = note {
        result["note"] = json!(note);
    }
    Ok(result)
}

fn shown(host: &SkinHost, preview: Preview, added: Option<&(Sheet, String)>) -> Value {
    let place = |at: Key| {
        let sheet = Sheet(at.0, at.1);
        let name = added.filter(|(own, _)| *own == sheet).map_or_else(|| sheet_text(host, sheet), |(_, name)| quoted_sheet(name));
        format!("{name}!{}", cell_text(at))
    };
    json!({
        "writes": preview.writes.iter().take(CELLS).map(|write| json!({
            "cell": place(write.at), "before": write.before, "after": write.after,
        })).collect::<Vec<_>>(),
        "results": preview.effects.iter().take(CELLS).map(|effect| json!({
            "cell": place(effect.at), "before": effect.before.value.display(), "after": effect.after.value.display(),
        })).collect::<Vec<_>>(),
        "number_formats": preview.properties.iter().filter_map(|property| match property {
            ModelPropertyDiff::NumberFormat { area, code } if area.0 == area.1 => Some(json!({ "range": place(area.0), "after": code })),
            ModelPropertyDiff::NumberFormat { area, code } => {
                Some(json!({ "range": format!("{}:{}", place(area.0), cell_text(area.1)), "after": code }))
            }
            _ => None,
        }).take(CELLS).collect::<Vec<_>>(),
        "warnings": preview.warnings,
    })
}

fn wait(host: &SkinHost, arguments: &Value, last: bool) -> Outcome {
    let seconds = arguments["seconds"].as_u64().unwrap_or(45).min(LONGEST_WAIT);
    let mut state = host.state.borrow_mut();
    let after = arguments["after"].as_u64().unwrap_or(state.chat.given);
    let news: Vec<_> = state.chat.lines.iter().filter(|said| said.number > after).filter_map(|said| match &said.what {
        What::Line { agent: None, text, .. } => Some(json!({ "number": said.number, "person_said": text })),
        What::Decided { proposal, accepted, rejected } => Some(json!({
            "number": said.number, "proposal": proposal.0,
            "decision": if rejected.is_empty() { "accepted" } else if accepted.is_empty() { "rejected" } else { "accepted in part" },
        })),
        What::Line { .. } => None,
    }).collect();
    if news.is_empty() && !last && seconds > 0 {
        drop(state);
        host.listening(true);
        return Outcome::Later(seconds);
    }
    state.chat.given = state.chat.last;
    let through = state.chat.last;
    drop(state);
    if !news.is_empty() {
        host.listening(false);
    }
    let nothing = news.is_empty().then_some("Nothing new. Call wait_for_message again to go on listening.");
    Outcome::Said(json!({ "news": news, "last_number": through, "note": nothing }))
}
