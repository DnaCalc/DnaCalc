//! What an agent can do at the door: look, read, offer changes, and talk with the person.
use super::{What, page};
use super::reach::Reach;
use crate::{SkinHost, State, query as serve};
use calc_skin::address::{address, quoted_sheet};
use calc_skin::grid::{Area, Key, Sheet};
use calc_skin::query::{self, Query};
use calc_skin::{
    AgentAccess, Batch, Budget, Change, Coverage, FunctionSource, Interest, ModelChange, ModelPropertyDiff, NameChange, NameScope, Notation, Operation, Preview, PreviewDepth,
    Proposal, ProposalId, ProposalStatus, ProposalUnit, RawValue, Refusal, SourceRef, TrialAnswer, UnitId, WorkbookPort,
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
pub(super) const BLIND: &str = "The person lets you build and not see: you get no cells and no results. Ask them in the chat what stands where, or to let you see some sheets, which they choose in the card of the AI mark in DNA Calc.";

pub(super) enum Outcome {
    Said(Value),
    /// What a page shows, and the same in words.
    Page(Value, String),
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
            "description": "Start here. What the person lets you see and do, the add-ins, and as far as you may see them: sheets with their used range, tables with their columns, defined names, views, what the person has selected, and proposals that wait for them.",
            "inputSchema": { "type": "object", "properties": {}, "additionalProperties": false },
            "annotations": read_only,
        },
        {
            "name": "read_cells",
            "title": "Read cells",
            "description": "Every cell of a range that holds something: what was entered, formula included, the text it shows, and the exact number where the text is rounded or a date.",
            "inputSchema": {
                "type": "object",
                "properties": { "range": { "type": "string", "description": range } },
                "required": ["range"], "additionalProperties": false,
            },
            "annotations": read_only,
        },
        {
            "name": "find_functions",
            "title": "Find functions",
            "description": "The functions that formulas here can call beside Excel's own: those of add-ins, and of this workbook. Each comes with its arguments, its maker's descriptions, and formulas of the workbook that use it. not_described names what its maker left out: look at the uses, try it, and ask the person when you still doubt. Look here before you write a calculation of your own.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "text": { "type": "string", "description": "What it should do, in a few words: price of an option. Without it, what there is." },
                    "from": { "type": "string", "description": "Only those of this add-in." },
                },
                "additionalProperties": false,
            },
            "annotations": read_only,
        },
        {
            "name": "try_values",
            "title": "Try values",
            "description": "What cells would show if other cells held other values, or what one formula gives. Nothing is written, and the workbook stays as it is. Use it for what-if questions, for searches, and to learn how a function behaves.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "tries": {
                        "type": "array", "minItems": 1, "maxItems": TRIES,
                        "items": { "type": "object", "description": "The cells and the value each holds in this try, such as {\"Loan!B2\": 0.04, \"Loan!B3\": 20}. Numbers as numbers: 4% is 0.04." },
                    },
                    "show": { "type": "array", "items": { "type": "string" }, "description": "The cells or ranges whose results you want, such as Loan!B4." },
                    "formula": { "type": "string", "description": "A formula to work out instead, such as =PMT(0.04/12,240,-200000). Leave tries and show out." },
                    "on": { "type": "string", "description": "The cell whose sheet the formula stands on. The first sheet without it." },
                },
                "additionalProperties": false,
            },
            "annotations": read_only,
        },
        page::tool(),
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
                                "enter": { "type": ["string", "number"], "description": "What a person would type: =B2*1.15, 1200, 15%, Rent. In a range of several cells, a formula's relative references are for the first cell and follow in the others." },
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
        "find_functions" => done(functions(host, arguments)),
        "try_values" => done(attempt(host, arguments)),
        "show_page" => page::call(host, arguments).map_or_else(Outcome::Refused, |(value, words)| Outcome::Page(value, words)),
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

pub(super) fn ask<Q: Query>(host: &SkinHost, question: Q) -> Result<calc_skin::Answer<Q::Answer>, String> {
    host.agent_port("reading").ask(question.request(), BUDGET).and_then(Q::decode).map_err(refused)
}

/// The same for what is drawn while the workbook is read.
pub(super) fn ask_in<Q: Query>(state: &State, question: Q) -> Result<Q::Answer, String> {
    serve::answer(state, &question.request(), BUDGET).and_then(Q::decode).map(|answer| answer.body).map_err(refused)
}

pub(super) fn cell_text(at: Key) -> String {
    address(at.2, at.3)
}

pub(super) fn area_text(area: Area) -> String {
    if area.0 == area.1 { cell_text(area.0) } else { format!("{}:{}", cell_text(area.0), cell_text(area.1)) }
}

pub(super) fn sheet_text(host: &SkinHost, sheet: Sheet) -> String {
    sheet_in(&host.state.borrow(), sheet)
}

pub(super) fn sheet_in(state: &State, sheet: Sheet) -> String {
    serve::address_book(state).sheets.into_iter().find(|(own, _)| *own == sheet).map_or_else(String::new, |(_, name)| quoted_sheet(&name))
}

fn look(host: &SkinHost) -> Result<Value, String> {
    let reach = Reach::of(host);
    let mut told = json!({ "you_may": reach.told(host) });
    let addins = ask(host, query::AddinsOf {})?.body.addins;
    let functions = ask(host, query::FunctionsOf {})?.body.functions;
    let mut origins: Vec<(String, usize)> = Vec::new();
    for function in functions.iter().filter(|function| function.source == FunctionSource::Addin) {
        match origins.iter_mut().find(|(own, _)| *own == function.origin) {
            Some(own) => own.1 += 1,
            None => origins.push((function.origin.clone(), 1)),
        }
    }
    let mut listed: Vec<Value> = addins.iter().filter(|addin| addin.state == calc_skin::AddinState::Loaded)
        .map(|addin| json!({ "name": addin.label, "functions": addin.features.function_count })).collect();
    for (name, count) in origins {
        let known = |addin: &calc_skin::AddinSummary| addin.label == name || addin.place.rsplit(['/', '\\']).next() == Some(name.as_str());
        if !addins.iter().any(known) {
            listed.push(json!({ "name": name, "functions": count }));
        }
    }
    told["addins"] = json!(listed);
    if reach.blind() && !reach.names() {
        host.agent_got("What the add-ins are called");
        return Ok(told);
    }

    let book = ask(host, query::Summary)?.body;
    let (names, tables, selection, waiting) = {
        let state = host.state.borrow();
        let waiting: Vec<_> = state.proposals.values().filter(|staged| staged.review.units.iter().any(|unit| unit.status == ProposalStatus::Pending))
            .map(|staged| json!({ "proposal": staged.review.id.0, "why": staged.review.intent })).collect();
        let held = state.session();
        let tables: Vec<_> = held.host().model().definitions().tables().iter().map(|table| crate::inventory::table_info(held.host(), table)).collect();
        (named_places(&state), tables, state.selection(), waiting)
    };
    told["workbook"] = json!(book.name);
    let census = if reach.blind() { Default::default() } else { ask(host, query::CensusOf { scope: SourceRef::Workbook })?.body };
    told["sheets"] = book.sheets.iter().filter(|sheet| reach.names_on(sheet.sheet)).map(|sheet| {
        let mut one = json!({ "name": sheet.name, "visible": sheet.visible, "worksheet": sheet.worksheet });
        if reach.reads(sheet.sheet) {
            let counted = census.sheets.iter().find(|counted| counted.sheet == sheet.sheet);
            one["used"] = json!(counted.and_then(|counted| counted.used).map(area_text));
            one["formulas"] = json!(counted.map(|counted| counted.formulas));
            one["errors"] = json!(counted.map(|counted| counted.errors.clone()));
        }
        one
    }).collect();
    told["tables"] = tables.iter().map(|table| (Sheet(table.area.0.0, table.area.0.1), table)).filter(|(sheet, _)| reach.names_on(*sheet)).map(|(sheet, table)| {
        let mut one = json!({ "name": table.name, "sheet": sheet_text(host, sheet), "columns": table.columns });
        if reach.reads(sheet) {
            one["range"] = json!(area_text(table.area));
        }
        one
    }).collect();
    told["names"] = names.iter().filter(|(_, _, place)| reach.names() || place.is_some_and(|sheet| reach.reads(sheet))).map(|(scope, name, _)| match scope {
        NameScope::Sheet(sheet) => format!("{}!{name}", sheet_text(host, *sheet)),
        NameScope::Workbook => name.clone(),
    }).collect();
    if reach.blind() {
        host.agent_got("What the sheets, tables, columns and names are called");
        return Ok(told);
    }
    told["selected"] = match (&selection.target, selection.active) {
        (SourceRef::Cells { sheet, areas }, _) if reach.reads(*sheet) => {
            let sheet = sheet_text(host, *sheet);
            json!(areas.iter().map(|area| format!("{sheet}!{}", area_text(*area))).collect::<Vec<_>>().join(","))
        }
        (SourceRef::Cells { .. }, _) => Value::Null,
        (_, Some(at)) if reach.reads(Sheet(at.0, at.1)) => json!(format!("{}!{}", sheet_text(host, Sheet(at.0, at.1)), cell_text(at))),
        _ => Value::Null,
    };
    if reach.whole() {
        told["views"] = {
            let state = host.state.borrow();
            let held = state.session();
            let mut views: Vec<String> = held.host().model().view_part().documents().map(|document| document.view.to_string()).collect();
            views.sort();
            views.dedup();
            json!(views)
        };
    }
    told["proposals_waiting"] = json!(waiting);
    host.agent_got("An overview of the workbook");
    Ok(told)
}

/// Every defined name a person sees, and the worksheet it stands for one range of.
fn named_places(state: &crate::State) -> Vec<(NameScope, String, Option<Sheet>)> {
    let book = serve::address_book(state);
    let held = state.session();
    held.host().defined_names().iter().filter(|name| !name.hidden).map(|name| {
        let place = match SourceRef::parse(name.formula.trim_start_matches('='), Notation::A1, &book) {
            Ok(SourceRef::Cells { sheet, .. }) => Some(sheet),
            _ => None,
        };
        (crate::inventory::name_scope(name.scope), name.name.clone(), place)
    }).collect()
}

/// The area `text` names, when the agent may use it. Of a place it may not see it learns no more than of none.
pub(super) fn reached(host: &SkinHost, reach: &Reach, text: Option<&str>, added: Option<&(Sheet, String)>) -> Result<(Sheet, Area), String> {
    reached_in(&host.state.borrow(), reach, text, added)
}

pub(super) fn reached_in(state: &State, reach: &Reach, text: Option<&str>, added: Option<&(Sheet, String)>) -> Result<(Sheet, Area), String> {
    let found = area(state, text, added);
    if !matches!(reach.0.access, AgentAccess::Sheets { .. }) {
        return found;
    }
    found.ok().filter(|(sheet, _)| reach.reads(*sheet) || added.is_some_and(|(own, _)| own == sheet))
        .ok_or_else(|| format!("There is no range {} on the sheets that the person lets you use. look_at_workbook lists them.", text.unwrap_or_default()))
}

/// The one area `text` names. `added` is the sheet the same proposal adds.
fn area(state: &State, text: Option<&str>, added: Option<&(Sheet, String)>) -> Result<(Sheet, Area), String> {
    let text = text.ok_or("Give a range, such as Sheet1!A1:D20.")?;
    let mut book = serve::address_book(state);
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
    let areas = serve::source_areas(state, &source).map_err(refused)?;
    let [one] = areas.as_slice() else { return Err(format!("{text} is more than one range.")) };
    Ok((Sheet::of(one.sheet()), Area::of(*one)))
}

/// What the cell holds, exactly: the text it shows is rounded, and a date hides a number.
fn exact(cell: &calc_skin::WorkbookCell) -> Option<Value> {
    let value = &cell.shown.value;
    let RawValue::Number { bits } = value else { return None };
    let number = f64::from_bits(*bits);
    let text = value.display();
    (text != cell.text && text != cell.input).then(|| json!(number))
}

fn read(host: &SkinHost, arguments: &Value) -> Result<Value, String> {
    let reach = Reach::of(host);
    if reach.blind() {
        return Err(BLIND.into());
    }
    let (sheet, area) = reached(host, &reach, arguments["range"].as_str(), None)?;
    // A whole sheet or column is its used part.
    let census = ask(host, query::CensusOf { scope: SourceRef::Cells { sheet, areas: vec![area] } })?.body;
    let name = sheet_text(host, sheet);
    let range = format!("{name}!{}", area_text(area));
    host.agent_got(range.clone());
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
            if let Some(number) = exact(cell) {
                one["number"] = number;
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

/// How many functions one answer describes, how many of their uses it shows, and how many formulas are searched for them.
const FUNCTIONS: usize = 30;
const USES: usize = 3;
const SEARCHED: usize = 50_000;

/// The functions of add-ins, and of this workbook, that fit the words best. Without words, what there is.
fn functions(host: &SkinHost, arguments: &Value) -> Result<Value, String> {
    let reach = Reach::of(host);
    let all = ask(host, query::FunctionsOf {})?.body.functions;
    let all: Vec<_> = all.into_iter().filter(|function| function.source == FunctionSource::Addin || reach.names()).collect();
    let from = arguments["from"].as_str().map(str::trim).filter(|from| !from.is_empty());
    let words: Vec<String> = arguments["text"].as_str().unwrap_or_default().to_lowercase()
        .split(|letter: char| !letter.is_alphanumeric()).filter(|word| word.len() > 1).map(str::to_owned).collect();
    let mut found: Vec<(usize, &calc_skin::FunctionFacts)> = all.iter().filter(|function| {
        from.is_none_or(|from| function.origin.to_lowercase().contains(&from.to_lowercase()))
    }).filter_map(|function| {
        let name = function.name.to_lowercase();
        let about = format!("{} {}", function.description, function.category).to_lowercase();
        let arguments = function.arguments.iter().map(|argument| format!("{} {}", argument.name, argument.description)).collect::<Vec<_>>().join(" ").to_lowercase();
        let score: usize = words.iter().map(|word| {
            // `prices` finds price.
            let word = word.strip_suffix('s').filter(|word| word.len() > 2).unwrap_or(word);
            6 * usize::from(name.contains(word)) + 3 * usize::from(about.contains(word)) + usize::from(arguments.contains(word))
        }).sum();
        (words.is_empty() || score > 0).then_some((score, function))
    }).collect();
    found.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.name.cmp(&b.1.name)));
    let count = found.len();
    found.truncate(FUNCTIONS);
    let mut uses = vec![Vec::new(); found.len()];
    if !reach.blind() {
        let state = host.state.borrow();
        let held = state.session();
        let sheets: Vec<_> = held.host().sheets().iter().map(|sheet| sheet.id()).filter(|sheet| reach.reads(Sheet::of(*sheet))).collect();
        let calls: Vec<_> = found.iter().map(|(_, function)| format!("{}(", function.name.to_uppercase())).collect();
        for at in sheets.into_iter().flat_map(|sheet| held.host().formula_cells(sheet)).take(SEARCHED) {
            let text = held.host().shown_formula_text(at, &calc_host::search::entry_text(held.host().model().cell(at)));
            let upper = text.to_uppercase();
            for (call, uses) in calls.iter().zip(&mut uses) {
                let whole = || upper.match_indices(call.as_str()).any(|(found, _)| {
                    !upper[..found].ends_with(|letter: char| letter.is_alphanumeric() || matches!(letter, '_' | '.'))
                });
                if uses.len() < USES && whole() {
                    uses.push((Key::of(at), text.clone()));
                }
            }
        }
    }
    let mut described = Vec::new();
    for ((_, function), uses) in found.iter().zip(uses) {
        let mut missing = Vec::new();
        if function.description.trim().is_empty() {
            missing.push("what it does".to_owned());
        }
        if function.arguments.is_empty() {
            missing.push("its arguments".to_owned());
        }
        missing.extend(function.arguments.iter().filter(|argument| argument.description.trim().is_empty()).map(|argument| format!("the argument {}", argument.name)));
        let mut one = json!({
            "name": function.name,
            "from": match function.source {
                FunctionSource::Addin => format!("the add-in {}", function.origin),
                FunctionSource::Vba => format!("this workbook's VBA module {}", function.origin),
                FunctionSource::Name => "a LAMBDA that this workbook names".into(),
            },
            "category": function.category,
            "description": function.description,
            "arguments": function.arguments.iter().map(|argument| json!({
                "name": argument.name, "description": argument.description, "optional": argument.optional, "repeats": argument.repeats,
            })).collect::<Vec<_>>(),
        });
        if !function.help_topic.is_empty() {
            one["more_help"] = json!(function.help_topic);
        }
        if !missing.is_empty() {
            one["not_described"] = json!(missing);
        }
        if !uses.is_empty() {
            one["used_in"] = uses.iter().map(|(at, text)| {
                let place = format!("{}!{}", sheet_text(host, Sheet(at.0, at.1)), cell_text(*at));
                host.agent_got(format!("{place}, a formula that calls {}", function.name));
                json!({ "cell": place, "formula": text })
            }).collect();
        }
        described.push(one);
    }
    host.agent_got("What functions there are, with their descriptions");
    let note = if all.is_empty() {
        Some("There is no function here beside Excel's own.".to_owned())
    } else if count == 0 {
        Some("No function fits these words. Leave text out to see what there is.".to_owned())
    } else if count > described.len() {
        Some(format!("{} more fit. Use other words, or from.", count - described.len()))
    } else {
        None
    };
    Ok(json!({ "functions": described, "note": note }))
}

/// Tries in one request, and cells each of them shows.
const TRIES: usize = 200;
const SHOWN: usize = 100;

/// What cells would show if others held other values, or what a formula gives. Nothing is written.
fn attempt(host: &SkinHost, arguments: &Value) -> Result<Value, String> {
    let reach = Reach::of(host);
    if reach.blind() {
        return Err(BLIND.into());
    }
    let calls = reach.0.calls;
    if let Some(formula) = arguments["formula"].as_str().map(str::trim).filter(|formula| !formula.is_empty()) {
        if !formula.starts_with('=') {
            return Err("A formula begins with =.".into());
        }
        if !reach.stays_inside(host, formula) {
            return Err("This formula reads something beside the sheets that the person lets you use, so you can't try it. Propose it, and they see the result.".into());
        }
        let place = arguments["on"].as_str();
        let (sheet, area) = match place {
            Some(_) => reached(host, &reach, place, None)?,
            None => {
                let first = serve::address_book(&host.state.borrow()).sheets.into_iter().map(|(sheet, _)| sheet).find(|sheet| reach.reads(*sheet))
                    .ok_or("There is no sheet to try it on.")?;
                (first, Area(Key(first.0, first.1, 1, 1), Key(first.0, first.1, 1, 1)))
            }
        };
        let len = formula.encode_utf16().count() - 1;
        let value = ask(host, query::EvaluateDraftPart { at: area.0, formula: formula.into(), start: 1, len, calls }).map_err(|why| uncalled(why, calls))?.body;
        host.agent_got(format!("The result of a formula it tried on {}", sheet_text(host, sheet)));
        return Ok(json!({ "formula": formula, "gives": value.literal }));
    }
    let places = arguments["show"].as_array().filter(|places| !places.is_empty()).ok_or("Name the cells to look at in show, or give a formula.")?;
    let mut results = Vec::new();
    for place in places {
        let (_, area) = reached(host, &reach, place.as_str(), None)?;
        let (first, last) = (area.0, area.1);
        let cells = u64::from(last.2 - first.2 + 1) * u64::from(last.3 - first.3 + 1);
        if results.len() as u64 + cells > SHOWN as u64 {
            return Err(format!("Show at most {SHOWN} cells."));
        }
        results.extend((first.2..=last.2).flat_map(|row| (first.3..=last.3).map(move |column| Key(first.0, first.1, row, column))));
    }
    let tries = arguments["tries"].as_array().filter(|tries| (1..=TRIES).contains(&tries.len()))
        .ok_or_else(|| format!("Give 1 to {TRIES} tries, each an object such as {{\"Loan!B2\": 0.04}}."))?;
    let mut states = Vec::new();
    for one in tries {
        let given = one.as_object().filter(|given| !given.is_empty()).ok_or("Each try names cells and the value each one holds in it.")?;
        states.push(given.iter().map(|(place, value)| {
            let (_, area) = reached(host, &reach, Some(place), None)?;
            if area.0 != area.1 {
                return Err(format!("{place} is more than one cell."));
            }
            Ok((area.0, match value {
                Value::Number(number) => RawValue::Number { bits: number.as_f64().unwrap_or(f64::NAN).to_bits() },
                Value::Bool(value) => RawValue::Logical(*value),
                Value::String(text) => RawValue::Text(text.encode_utf16().collect()),
                Value::Null => RawValue::Blank,
                _ => return Err(format!("Give a number, a text, true or false for {place}.")),
            }))
        }).collect::<Result<Vec<_>, String>>()?);
    }
    let answers = ask(host, query::TrialsOf { states, results: results.clone(), calls, anyway: false })?.body;
    let name = |at: Key| format!("{}!{}", sheet_text(host, Sheet(at.0, at.1)), cell_text(at));
    let shown: Vec<_> = tries.iter().zip(&answers).map(|(given, answers)| {
        let mut one = json!({ "with": given, "shows": {} });
        for (at, answer) in results.iter().zip(answers) {
            one["shows"][name(*at)] = match answer {
                TrialAnswer::Shows { value: RawValue::Number { bits }, text } => json!({ "text": text, "number": f64::from_bits(*bits) }),
                TrialAnswer::Shows { text, .. } => json!({ "text": text }),
                TrialAnswer::Withheld { reason } => json!({ "not_known": uncalled(reason.clone(), calls) }),
            };
        }
        one
    }).collect();
    host.agent_got(format!("Results of values it tried, in {}", results.iter().take(3).map(|at| name(*at)).collect::<Vec<_>>().join(", ")));
    let note = (answers.len() < tries.len()).then(|| format!("Time ran out after {} tries. Ask for the rest again.", answers.len()));
    Ok(json!({ "tries": shown, "note": note, "written": "Nothing. To put values in the workbook, use propose_changes." }))
}

/// A call that the person has not allowed has a way out that the reason alone doesn't name.
pub(super) fn uncalled(why: String, calls: bool) -> String {
    let about = why.to_lowercase();
    if calls || !(about.contains("add-in") || about.contains("macro") || about.contains("vba")) {
        return why;
    }
    format!("{why} The person can allow it: Let it call add-in functions and macros, in the card of the AI mark.")
}

/// The project's code as the VBA editor shows it. A project that is locked for viewing is refused, as Excel does.
fn macros(host: &SkinHost, arguments: &Value) -> Result<Value, String> {
    if !Reach::of(host).whole() {
        return Err("The person lets you see this workbook's macros only with Whole workbook.".into());
    }
    host.agent_got(arguments["module"].as_str().map_or_else(|| "The list of macros".to_owned(), |name| format!("The code of {name}")));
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

fn change(host: &SkinHost, reach: &Reach, asked: &Value, first: bool, added: &mut Option<(Sheet, String)>) -> Result<(ModelChange, Option<SourceRef>), String> {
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
        let sheet = serve::address_book(&state).sheets.into_iter().find(|(own, name)| name.eq_ignore_ascii_case(old) && (reach.blind() || reach.reads(*own)))
            .ok_or_else(|| format!("There is no sheet {old}."))?.0;
        return Ok((ModelChange::RenameSheet { sheet, name: to.into() }, Some(SourceRef::Sheet(sheet))));
    }
    let (sheet, area) = reached(host, reach, text("range"), added.as_ref())?;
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
    // A number as such, which no region reads in another way.
    if let Some(number) = asked["enter"].as_f64() {
        return Ok((ModelChange::EnterLiteral { at: area.0, areas: vec![area], value: RawValue::Number { bits: number.to_bits() } }, source));
    }
    let entry = asked["enter"].as_str().filter(|text| !text.is_empty()).ok_or("Use clear to empty cells.")?;
    // The text alone decides this, so an agent that sees nothing may know it.
    if entry.starts_with('=') {
        calc_formula_kernel::entry::interpret_entry(entry).map_err(|fault| format!("{entry}: {fault}"))?;
        // Of what the workbook would refuse it hears nothing later, so this says what the text alone shows.
        if let Some(fault) = calc_formula_kernel::parse_formula(entry).diagnostics().first().filter(|_| reach.blind()) {
            return Err(format!("{entry}: there's a problem with this formula: {}", fault.message));
        }
    }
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
    let reach = Reach::of(host);
    let why = arguments["why"].as_str().map(str::trim).filter(|why| !why.is_empty() && why.len() <= super::LINE)
        .ok_or("Say in why what the proposal does.")?;
    let asked = arguments["changes"].as_array().filter(|changes| (1..=CHANGES).contains(&changes.len()))
        .ok_or_else(|| format!("Give 1 to {CHANGES} changes."))?;
    // A new sheet and a cell format each stand alone in a step, which is prepared on the workbook the steps
    // before it leave. Other changes that follow each other share one.
    let mut steps: Vec<Step> = Vec::new();
    let mut added = None;
    for (at, one) in asked.iter().enumerate() {
        let (change, source) = change(host, &reach, one, at == 0, &mut added)?;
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
        let waiting = state.proposals.values().filter(|staged| staged.review.units.iter().any(|unit| unit.status == ProposalStatus::Pending)).count()
            + state.chat.unprepared;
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
    let offered = host.agent_port(&id).run(Operation::Propose(Proposal { at, intent: why.into(), units })).map_err(refused);
    if reach.blind() {
        // Whether it could be prepared can depend on what the cells hold, so the person hears of it and the agent doesn't.
        if let Err(reason) = offered {
            let mut state = host.state.borrow_mut();
            let agent = Some(state.chat.agent.clone().unwrap_or_else(|| "Agent".into()));
            let text = format!("{why}\n\nDNA Calc could not prepare this change: {reason} Your agent is not told, because it may not see the workbook. Tell it here if you want it to try again.");
            state.chat.add(What::Line { agent, text, proposal: None });
            state.chat.unprepared += 1;
            state.proposal_revision += 1;
        }
        return Ok(json!({
            "proposal": id,
            "status": "With the person. wait_for_message tells you what they decide.",
            "note": "You may not see the workbook, so this says nothing of its results, and nothing if DNA Calc could not prepare the change. The person sees both.",
        }));
    }
    offered?;
    // A formula can bring in what stands on a sheet the agent may not see.
    let inside = asked.iter().filter_map(|one| one["enter"].as_str()).all(|entry| reach.stays_inside(host, entry));
    let look = |depth| crate::proposal::preview(&mut host.state.borrow_mut(), &ProposalId(id.clone()), &ids, depth).map_err(refused);
    let whole = look(PreviewDepth::WithEffects { budget: BUDGET }).ok().filter(|preview| preview.refusal.is_none());
    let note = whole.is_none().then_some("The results are known only after the person accepts.");
    // The person sees the proposal by now, also when there is no preview of it.
    let mut result = match whole.map_or_else(|| look(PreviewDepth::WritesOnly), Ok) {
        Ok(mut preview) => {
            let own = |at: Key| reach.reads(Sheet(at.0, at.1)) || added.as_ref().is_some_and(|(sheet, _)| *sheet == Sheet(at.0, at.1));
            preview.effects.retain(|effect| inside && own(effect.at));
            shown(host, preview, added.as_ref())
        }
        Err(why) => json!({ "preview": format!("Not available: {why}") }),
    };
    result["proposal"] = json!(id);
    result["status"] = json!("Waiting for the person. wait_for_message tells you what they decide.");
    let note = if inside { note } else { Some("This reads something beside the sheets that the person lets you use, so they see its results and you don't.") };
    host.agent_got(format!("The preview of its proposal: {why}"));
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
