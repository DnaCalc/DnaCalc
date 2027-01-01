//! `recalc`, `get`, `set` and `run`.

use crate::session::{self, cell_json, provenance};
use crate::{Cli, Failure, RunAction, fail};
use calc_host::{HostSession, Selection, SkinIntent};
use calc_host_vba::{DialogAnswer, DialogAnswers, DialogCall};
use calc_host_vba::calcforms::FormStep;
use serde_json::{Value, json};

fn counts(session: &HostSession) -> (u64, u64, u64, u64) {
    let sheets: Vec<_> = session.host().sheets().iter().map(|s| s.id()).collect();
    let (mut total, mut calculated, mut refused, mut other) = (0, 0, 0, 0);
    for sheet in sheets {
        let formulas = session.host().formula_cells(sheet);
        for cell in session::project(session, formulas) {
            total += 1;
            match provenance(cell.value()).0 {
                "calculated" => calculated += 1,
                "not-modelled" => refused += 1,
                _ => other += 1,
            }
        }
    }
    (total, calculated, refused, other)
}

fn summary(book: &session::Book, cli: &Cli, saved: Option<Value>) -> (Value, u8) {
    let (total, calculated, refused, other) = counts(&book.session.borrow());
    let mut report = json!({
        "book": cli.book,
        "macros": book.macros,
        "formula_cells": total,
        "calculated": calculated,
        "refused": refused,
        "not_current": other,
    });
    if book.waiting.get() > 0 {
        report["waiting"] = json!(book.waiting.get());
    }
    if let Some(saved) = saved {
        report["saved"] = saved;
    }
    (report, u8::from(refused + other > 0))
}

pub(crate) fn recalc(cli: &Cli) -> Result<(Value, u8), Failure> {
    if !cli.positional.is_empty() {
        return Err(fail(crate::USAGE));
    }
    let book = session::open(cli)?;
    book.recalculate(&mut book.session.borrow_mut())?;
    let saved = match &cli.out {
        Some(path) => Some(book.saved(&mut book.session.borrow_mut(), &cli.book, path)?),
        None => None,
    };
    Ok(summary(&book, cli, saved))
}

pub(crate) fn get(cli: &Cli) -> Result<(Value, u8), Failure> {
    if cli.positional.is_empty() {
        return Err(fail("get needs at least one cell"));
    }
    let book = session::open(cli)?;
    let mut session = book.session.borrow_mut();
    let at: Vec<_> = cli
        .positional
        .iter()
        .map(|t| session::parse_cell(&session, t))
        .collect::<Result<_, _>>()?;
    let before = session::project(&session, at.clone());
    book.recalculate(&mut session)?;
    let after = session::project(&session, at);
    let cells: Vec<Value> = before
        .iter()
        .zip(&after)
        .map(|(b, a)| {
            let mut row = cell_json(&session, a);
            if let (_, Some(cached), _) = provenance(b.value())
                && provenance(b.value()).0 == "file-cached"
            {
                row["cached"] = session::value_json(&cached);
            }
            row
        })
        .collect();
    let refused = cells.iter().any(|cell| cell["provenance"] == "not-modelled");
    Ok((json!({"book": cli.book, "macros": book.macros, "cells": cells}), u8::from(refused)))
}

pub(crate) fn set(cli: &Cli) -> Result<(Value, u8), Failure> {
    if cli.positional.is_empty() || cli.positional.len() % 2 != 0 {
        return Err(fail("set needs <cell> <text> pairs"));
    }
    let book = session::open(cli)?;
    let mut session = book.session.borrow_mut();
    let mut at = Vec::new();
    for pair in cli.positional.chunks(2) {
        let cell = session::parse_cell(&session, &pair[0])?;
        let receipt = session.dispatch(SkinIntent::EnterCell {
            at: cell,
            text: pair[1].clone(),
        });
        if !receipt.accepted() {
            return Err(fail(format!("entering {} was refused: {receipt:?}", pair[0])));
        }
        at.push(cell);
    }
    book.recalculate(&mut session)?;
    let saved = match &cli.out {
        Some(path) => Some(book.saved(&mut session, &cli.book, path)?),
        None => None,
    };
    let after = session::project(&session, at);
    let cells: Vec<Value> = after.iter().map(|c| cell_json(&session, c)).collect();
    let notice = session.take_unread_link();
    drop(session);
    let (mut report, code) = summary(&book, cli, saved);
    report["cells"] = json!(cells);
    if let Some(notice) = notice {
        report["notice"] = json!(notice);
    }
    Ok((report, code))
}

/// A `--arg` as a procedure argument: a finite number or `TRUE`/`FALSE`, otherwise text.
fn procedure_argument(arg: &str) -> calc_host_vba::ProcedureArg {
    if let Ok(number) = arg.parse::<f64>()
        && number.is_finite()
    {
        calc_host_vba::ProcedureArg::Number(number)
    } else if arg.eq_ignore_ascii_case("true") || arg.eq_ignore_ascii_case("false") {
        calc_host_vba::ProcedureArg::Bool(arg.eq_ignore_ascii_case("true"))
    } else {
        calc_host_vba::ProcedureArg::Text(arg.to_owned())
    }
}

fn result_json(result: &calc_host_vba::ProcedureResult) -> Value {
    use calc_host_vba::ProcedureResult as R;
    match result {
        R::Empty => json!({"type": "empty"}),
        R::Bool(b) => json!({"type": "logical", "value": b}),
        R::Number(n) if n.is_finite() => json!({"type": "number", "value": n}),
        R::Number(n) => json!({"type": "number", "value": format!("{n:?}")}),
        R::Text(t) => json!({"type": "text", "value": t}),
        R::Other(kind) => json!({"type": "other", "vba_type": kind}),
    }
}

/// A failed request about an outside object as JSON, with one line of text that explains it.
fn outside_json(call: &calc_host_vba::OutsideCall) -> Value {
    let word = |value: &dyn std::fmt::Debug| format!("{value:?}").to_lowercase();
    json!({
        "text": call.to_string(),
        "request": word(&call.request),
        "class": call.class,
        "member": call.member,
        "binding": call.binding.as_ref().map(|binding| word(binding)),
        "route": call.route.as_ref().map(|route| word(route)),
        "decided_by": word(&call.decided_by),
        "hresult": call.server.as_ref().and_then(|server| server.hresult).map(|hr| format!("{:#010X}", hr as u32)),
        "server_text": call.server.as_ref().and_then(|server| server.description.clone()),
        "error": call.error.as_ref().map(|error| json!({"number": error.number, "description": error.description})),
        "module": call.location.as_ref().map(|at| at.module.clone()),
        "line": call.location.as_ref().map(|at| at.line),
    })
}

/// One invocation record as JSON: the entry, how it was reached, the outcome (success, runtime
/// error, typed refusal naming the member and its owning work package, not callable or failed)
/// and the policy's denials, caught by VBA or not.
fn invocation_json(record: &calc_host_vba::InvocationRecord) -> Value {
    use calc_host_vba::Outcome as O;
    let outcome = match &record.outcome {
        O::Success(value) => json!({"kind": "success", "result": result_json(value)}),
        O::RuntimeError { number, description, source } => json!({
            "kind": "runtime-error", "number": number, "description": description, "source": source,
        }),
        O::NotCallable(why) => json!({"kind": "not-callable", "reason": why}),
        O::Refused { member, owner, reason } => json!({
            "kind": "refused", "member": member, "owner": owner, "reason": reason,
        }),
        O::NotAvailableHere { member, capability, route } => json!({
            "kind": "not-available-here", "member": member, "need": capability.key(), "route": route,
        }),
        O::Failed(why) => json!({"kind": "failed", "reason": why}),
    };
    let mut invocation = json!({
        "entry": record.entry,
        "invocation": match record.kind {
            calc_host_vba::InvocationKind::Command => "command",
            calc_host_vba::InvocationKind::ShapeClick => "shape-click",
        },
        "outcome": outcome,
        "denials": record.denials.iter().map(|d| json!({
            "capability": d.capability, "subject": d.subject, "layer": d.layer,
        })).collect::<Vec<_>>(),
        "allowed": record.allowed,
    });
    if let Some(call) = &record.outside_failure {
        invocation["outside_failure"] = outside_json(call);
    }
    if let Some(call) = record.own_failure.as_ref().filter(|_| !matches!(record.outcome, O::Success(_))) {
        invocation["last_failed_call"] = json!(call);
    }
    if !record.dialogs.is_empty() {
        invocation["dialogs"] = json!(dialog_rows(&record.dialogs));
    }
    invocation
}

fn dialog_rows(calls: &[DialogCall]) -> Vec<Value> {
    calls
        .iter()
        .map(|call| {
            let answer = match &call.answer {
                Some(DialogAnswer::Button(value) | DialogAnswer::DefaultButton(value)) => json!(value),
                Some(DialogAnswer::Text(value)) => json!(value),
                Some(DialogAnswer::File(Some(path))) => json!(path),
                Some(DialogAnswer::File(None)) => json!(false),
                Some(DialogAnswer::CloseForm) => json!("close"),
                None => Value::Null,
            };
            let mut dialog = json!({"member": call.member, "prompt": call.prompt, "answer": answer});
            if matches!(call.answer, Some(DialogAnswer::DefaultButton(_))) {
                dialog["source"] = json!("default-button");
            }
            dialog
        })
        .collect()
}

pub(crate) fn read_answers(path: Option<&str>) -> Result<DialogAnswers, Failure> {
    let Some(path) = path else {
        return Ok(DialogAnswers::default());
    };
    let bytes = std::fs::read(path)
        .map_err(|error| fail(format!("cannot read answers file {path}: {error}")))?;
    let mut fields: serde_json::Map<String, Value> = serde_json::from_slice(&bytes)
        .map_err(|error| fail(format!("invalid answers file {path}: {error}")))?;
    let msgbox = fields
        .remove("msgbox")
        .map(serde_json::from_value)
        .transpose()
        .map_err(|error| fail(format!("invalid msgbox answers in {path}: {error}")))?
        .unwrap_or_default();
    let msgbox_default_button = fields
        .remove("msgbox_default_button")
        .map(serde_json::from_value)
        .transpose()
        .map_err(|error| fail(format!("invalid msgbox_default_button in {path}: {error}")))?
        .unwrap_or_default();
    let inputbox = fields
        .remove("inputbox")
        .map(serde_json::from_value)
        .transpose()
        .map_err(|error| fail(format!("invalid inputbox answers in {path}: {error}")))?
        .unwrap_or_default();
    let file_open = normalize_file_answers(
        fields
            .remove("file_open")
            .map(serde_json::from_value)
            .transpose()
            .map_err(|error| fail(format!("invalid file_open answers in {path}: {error}")))?
            .unwrap_or_default(),
    );
    let file_save = normalize_file_answers(
        fields
            .remove("file_save")
            .map(serde_json::from_value)
            .transpose()
            .map_err(|error| fail(format!("invalid file_save answers in {path}: {error}")))?
            .unwrap_or_default(),
    );
    let userform_close = fields
        .remove("userform_close")
        .map(serde_json::from_value)
        .transpose()
        .map_err(|error| fail(format!("invalid userform_close answers in {path}: {error}")))?
        .unwrap_or_default();
    if let Some(name) = fields.keys().next() {
        return Err(fail(format!("unknown answers field {name:?} in {path}")));
    }
    Ok(DialogAnswers {
        msgbox,
        msgbox_default_button,
        msgbox_handler: None,
        inputbox,
        inputbox_handler: None,
        file_open,
        file_save,
        userform_close,
    })
}

fn normalize_file_answers(
    mut map: std::collections::BTreeMap<String, Option<String>>,
) -> std::collections::BTreeMap<String, Option<String>> {
    #[cfg(not(windows))]
    for value in map.values_mut().flatten() {
        if let Some(canonical) = calc_host_vba::macro_files::canonical_host_path(value) {
            *value = canonical.to_string_lossy().into_owned();
        }
    }
    map
}

pub(crate) fn run_macro(cli: &Cli) -> Result<(Value, u8), Failure> {
    #[cfg(target_os = "linux")]
    let prepared = cli.sandbox_plan.as_ref().map(|plan| &plan.answers);
    #[cfg(not(target_os = "linux"))]
    let prepared = None;
    let loaded;
    let answers = match prepared {
        Some(answers) => answers,
        None => {
            loaded = read_answers(cli.dialog_answers.as_deref())?;
            &loaded
        }
    };
    if cli.run_open {
        return run_open(cli, answers);
    }
    if cli.all_macros {
        return run_all(cli, answers);
    }
    let name = cli
        .macro_name
        .as_deref()
        .ok_or_else(|| fail("run needs --open, --macro <Module.Proc> or --all"))?;
    if cli.level == calc_macro_security::MacroSecurity::Off {
        return Err(fail(format!(
            "macro security is Off, so the file's VBA project does not run and {name} is not called; pass --macro-level guarded or unguarded"
        )));
    }
    let book = session::open_with_answers(cli, Some(answers))?;
    let own = || book.project().is_some_and(|project| project.procedures().iter().any(|own| {
        own.name.eq_ignore_ascii_case(name) || format!("{}.{}", own.module, own.name).eq_ignore_ascii_case(name)
    }));
    if let Some(command) = book.addins.command(name).filter(|_| !own()) {
        return run_addin_command(cli, &book, &command);
    }
    let Some(project) = book.project() else {
        let why = book.macros["reason"]
            .as_str()
            .unwrap_or("the file has no VBA project")
            .to_owned();
        let command = if cli.addins.is_empty() { "" } else { ", and no add-in of --addin registered a command of that name" };
        return Err(fail(format!("{name} was not called: {why}{command}")));
    };
    let args: Vec<_> = cli.macro_args.iter().map(|a| procedure_argument(a)).collect();
    // The command route: the Sub or Function runs against the live workbook session.
    let record = project.run_procedure_with_dialog_answers(&mut book.session.borrow_mut(), name, &args, answers);
    if let calc_host_vba::Outcome::NotCallable(why) = &record.outcome {
        return Err(fail(format!("{name} was not run: {why}")));
    }
    book.recalculate(&mut book.session.borrow_mut())?;
    // A macro that stopped halfway leaves the file at that name as it was.
    let finished = matches!(record.outcome, calc_host_vba::Outcome::Success(_));
    let saved = match &cli.out {
        Some(path) if finished => Some(book.saved(&mut book.session.borrow_mut(), &cli.book, path)?),
        _ => None,
    };
    let mut report = json!({
        "book": cli.book,
        "macro": name,
        "macros": book.macros,
        "invocation": invocation_json(&record),
    });
    if !cli.positional.is_empty() {
        let session = book.session.borrow();
        let at = cli.positional.iter().map(|cell| session::parse_cell(&session, cell)).collect::<Result<_, _>>()?;
        report["cells"] = session::project(&session, at).iter().map(|cell| cell_json(&session, cell)).collect();
    }
    let code = match &record.outcome {
        calc_host_vba::Outcome::Success(value) => {
            report["result"] = result_json(value);
            0
        }
        _ => 1,
    };
    if let Some(saved) = saved {
        report["saved"] = saved;
    } else if let Some(path) = &cli.out {
        report["not_saved"] = json!(format!("the macro did not finish, so {path} was not written"));
    }
    Ok((report, code))
}

/// `run --macro` with the name of a command that an add-in of `--addin` registered.
fn run_addin_command(cli: &Cli, book: &session::Book, command: &str) -> Result<(Value, u8), Failure> {
    if !cli.macro_args.is_empty() {
        return Err(fail(format!("{command} is an add-in's command, which takes no --arg")));
    }
    book.session.borrow_mut().select_default();
    book.run_addin_command(cli.level, command)?;
    book.recalculate(&mut book.session.borrow_mut())?;
    let saved = match &cli.out {
        Some(path) => Some(book.saved(&mut book.session.borrow_mut(), &cli.book, path)?),
        None => None,
    };
    let (mut report, code) = summary(book, cli, saved);
    report["macro"] = json!(command);
    book.name_missing_commands(&mut report);
    let session = book.session.borrow();
    let at = cli.positional.iter().map(|cell| session::parse_cell(&session, cell)).collect::<Result<_, _>>()?;
    report["cells"] = session::project(&session, at).iter().map(|cell| cell_json(&session, cell)).collect();
    Ok((report, code))
}

fn run_open(cli: &Cli, answers: &DialogAnswers) -> Result<(Value, u8), Failure> {
    if cli.all_macros || cli.macro_name.is_some() || !cli.macro_args.is_empty() || cli.fixtures {
        return Err(fail("--open takes cell addresses and cannot be combined with --all, --macro, --arg or --fixtures"));
    }
    if cli.level == calc_macro_security::MacroSecurity::Off {
        return Err(fail("macro security is Off; pass --macro-level guarded or unguarded"));
    }
    let mut clicks = Vec::new();
    let (opened, dialogs) = answers.capture(|| {
        let book = session::open_with_answers(cli, Some(answers))?;
        if book.project().is_none() && book.vba_addins.is_empty() && !book.addins.native_loaded() {
            let reason = book.macros["reason"].as_str().unwrap_or("the file has no VBA project");
            return Err(fail(format!("the project was not admitted on open: {reason}")));
        }
        let calculation = session::drain(&mut book.session.borrow_mut());
        let calculation = calculation.and_then(|()| book.run_due_vba_macro()).and_then(|()| book.run_asked_commands(cli.level));
        let session = book.session.borrow();
        let at_open = session.workbook_event_failures();
        let last_open_failure = at_open.failures.last().map_or(0, |failure| failure.sequence);
        let open_revision = session.host().revision().get();
        drop(session);
        let actions = if calculation.is_ok() {
            run_actions(&book, cli.level, &cli.run_actions, answers, &mut clicks)
        } else {
            Ok(())
        };
        Ok((book, calculation, last_open_failure, open_revision, actions))
    });
    let (book, calculation, last_open_failure, open_revision, actions) = opened?;
    let mut session = book.session.borrow_mut();
    let at = cli
        .positional
        .iter()
        .map(|cell| session::parse_cell(&session, cell))
        .collect::<Result<_, _>>()?;
    let cells: Vec<_> = session::project(&session, at)
        .iter()
        .map(|cell| cell_json(&session, cell))
        .collect();
    let events = session.workbook_event_failures();
    let failures: Vec<_> = events.failures.iter().map(|failure| json!({
        "event": format!("{:?}", failure.event),
        "sequence": failure.sequence,
        "phase": if failure.sequence <= last_open_failure { "open" } else { "action" },
        "reason": failure.reason,
    })).collect();
    let host = session.host();
    let initial_sheet = host.loaded().active_sheet().or_else(|| host.sheets().first().map(|s| s.id()));
    let active_sheet = session
        .active_chart()
        .or_else(|| session.selection().active.map(|at| at.sheet()))
        .or(initial_sheet);
    let name = |id| {
        host.sheets()
            .iter()
            .find(|sheet| Some(sheet.id()) == id)
            .map(|sheet| sheet.name().text().to_string_lossy())
    };
    let addins: Vec<_> = crate::application_addins::list_vba(&book.vba_addins);
    let code = u8::from(
        addins.iter().any(|addin| !addin.notes.is_empty()) ||
        clicks.iter().any(|click| click["outcome"]["kind"] != "success") ||
        !failures.is_empty() || events.omitted > 0 || calculation.is_err() || actions.is_err(),
    );
    let mut report = json!({
        "book": cli.book,
        "macros": book.macros,
        "open_revision": open_revision,
        "revision": session.host().revision().get(),
        "initial_sheet": name(initial_sheet),
        "active_sheet": name(active_sheet),
        "events_enabled": session.workbook_events_enabled(),
        "event_failures": failures,
        "event_failures_omitted": events.omitted,
        "cells": cells,
        "dialogs": dialog_rows(&dialogs),
    });
    if !addins.is_empty() {
        report["addins"] = json!(addins);
    }
    if !clicks.is_empty() {
        report["clicks"] = json!(clicks);
    }
    book.name_missing_commands(&mut report);
    if let Err(failure) = calculation {
        report["calculation_error"] = json!(failure.message);
    }
    if let Err(failure) = actions {
        report["action_error"] = json!(failure.message);
    }
    if code == 0
        && let Some(path) = &cli.out
    {
        report["saved"] = book.saved(&mut session, &cli.book, path)?;
    } else if let Some(path) = &cli.out {
        report["not_saved"] = json!(format!("not everything that was asked for finished, so {path} was not written"));
    }
    Ok((report, code))
}

fn run_actions(book: &session::Book, level: calc_macro_security::MacroSecurity, actions: &[RunAction], answers: &DialogAnswers, clicks: &mut Vec<Value>) -> Result<(), Failure> {
    for action in actions {
        let intent = match action {
            RunAction::Select(cell) => {
                let at = session::parse_cell(&book.session.borrow(), cell)?;
                Some(SkinIntent::Select(Selection::cell(at)))
            }
            RunAction::Enter(cell, text) => Some(SkinIntent::EnterCell {
                at: session::parse_cell(&book.session.borrow(), cell)?,
                text: text.clone(),
            }),
            RunAction::Key(key) => {
                let handled = book.macro_runtime.press_shortcut(key).map_err(|why| fail(why.description()))?;
                if !handled {
                    return Err(fail(format!("No macro is registered for {key}")));
                }
                None
            }
            RunAction::Click(name) => {
                let Some(project) = &book.project() else { return Err(fail("the file has no VBA project")) };
                let mut session = book.session.borrow_mut();
                let named = name.split_once('!').and_then(|(sheet, name)| {
                    let sheet = session.host().sheets().iter().find(|found| found.name().text().to_string_lossy().to_lowercase() == sheet.to_lowercase())?.id();
                    Some((sheet, name))
                });
                let name = named.map_or(name.as_str(), |(_, name)| name);
                if let Some((sheet, _)) = named {
                    let selection = session.selection_on(sheet);
                    if let Some(error) = session.dispatch(SkinIntent::Select(selection)).error {
                        return Err(fail(error.to_string()));
                    }
                }
                let host = session.host();
                let sheet = session.selection().active.map(|at| at.sheet()).unwrap_or_else(|| host.sheets()[0].id());
                let object = host.model().definitions().controls(sheet).iter()
                    .find(|control| control.name.eq_ignore_ascii_case(name)).map(|control| control.id)
                    .or_else(|| calc_host_vba::shown_shape(host.shapes(sheet), &|shape| shape.name.eq_ignore_ascii_case(name)).map(|shape| shape.id));
                let record = match object {
                    Some(id) => project.click_shape(&mut session, sheet, id, Some(answers)).map_err(fail)?,
                    None => project.run_procedure_with_dialog_answers(&mut session, name, &[], answers),
                };
                clicks.push(invocation_json(&record));
                None
            }
            RunAction::Show(what) => {
                let Some(project) = &book.project() else { return Err(fail("the file has no VBA project")) };
                let mut steps = what.split('!');
                let form = steps.next().unwrap_or_default();
                let steps = steps.map(|step| match step.split_once('=') {
                    Some((name, text)) => FormStep::Type(name.to_owned(), text.to_owned()),
                    None => FormStep::Press(step.to_owned()),
                }).collect();
                clicks.push(invocation_json(&project.show_form(&mut book.session.borrow_mut(), form, steps, answers)));
                None
            }
            RunAction::Calculate => Some(SkinIntent::Recalculate),
        };
        let mut session = book.session.borrow_mut();
        if let Some(intent) = intent && let Some(error) = session.dispatch(intent).error {
            return Err(fail(error.to_string()));
        }
        session::drain(&mut session)?;
        drop(session);
        book.run_due_vba_macro()?;
        book.run_asked_commands(level)?;
    }
    Ok(())
}

/// `run --all`: every public Sub and Function of the project that needs no argument, each in a
/// freshly opened session, so one entry's workbook edits or module state never reach another's
/// outcome. Entries that take required arguments are listed as `needs-arguments`.
fn run_all(cli: &Cli, answers: &DialogAnswers) -> Result<(Value, u8), Failure> {
    if cli.level == calc_macro_security::MacroSecurity::Off {
        return Err(fail("macro security is Off, so the file's VBA project does not run; pass --macro-level guarded or unguarded"));
    }
    let (prepared, first) = session::open_for_entries(cli)?;
    let Some(project) = first.project() else {
        let why = first.macros["reason"].as_str().unwrap_or("the file has no VBA project").to_owned();
        return Err(fail(format!("no macro was called: {why}")));
    };
    let entries: Vec<_> = project.procedures().into_iter().filter(|p| p.public).collect();
    let macros = first.macros.clone();
    let addins = first.addins.clone();
    drop(first);
    let (mut success, mut runtime, mut refused, mut other, mut skipped) = (0u64, 0u64, 0u64, 0u64, 0u64);
    let mut rows = Vec::new();
    for entry in entries {
        let qualified = format!("{}.{}", entry.module, entry.name);
        let kind = match entry.kind {
            calc_host_vba::ProcedureKind::Sub => "sub",
            calc_host_vba::ProcedureKind::Function => "function",
        };
        // A ParamArray, or an argument the caller must give, needs a fixture the baseline does
        // not invent: the entry is counted apart, never as a pass.
        let needs = entry.parameters.iter().any(|p| !p.optional || p.param_array);
        let fixture = if needs && cli.fixtures { entry.argument_fixture() } else { None };
        if needs && fixture.is_none() {
            skipped += 1;
            rows.push(json!({"entry": qualified, "procedure": kind, "invocation": "command",
                             "outcome": {"kind": "needs-arguments"}}));
            continue;
        }
        let missing = fixture.clone().unwrap_or_default();
        let book = session::reopen_with_addins(cli, &prepared, answers, addins.clone())?;
        let Some(project) = book.project() else {
            return Err(fail("the project was not admitted on reopening"));
        };
        let record = project.run_procedure_with_dialog_answers(
            &mut book.session.borrow_mut(), &qualified, &missing, answers,
        );
        match &record.outcome {
            calc_host_vba::Outcome::Success(_) => success += 1,
            calc_host_vba::Outcome::RuntimeError { .. } => runtime += 1,
            calc_host_vba::Outcome::Refused { .. } | calc_host_vba::Outcome::NotAvailableHere { .. } => refused += 1,
            _ => other += 1,
        }
        let mut row = invocation_json(&record);
        row["procedure"] = json!(kind);
        if fixture.is_some() {
            row["arguments"] = json!("fixture");
        }
        rows.push(row);
    }
    let report = json!({
        "book": cli.book,
        "macros": macros,
        "entries": rows.len(),
        "success": success,
        "runtime_error": runtime,
        "refused": refused,
        "failed": other,
        "needs_arguments": skipped,
        "invocations": rows,
    });
    Ok((report, u8::from(runtime + refused + other > 0)))
}

#[cfg(test)]
mod tests {
    use super::procedure_argument;
    use calc_host_vba::ProcedureArg;

    #[test]
    fn procedure_arguments_keep_nonfinite_spellings_as_text() {
        for text in ["NaN", "inf", "-Infinity", "1e999"] {
            assert_eq!(procedure_argument(text), ProcedureArg::Text(text.into()));
        }
        assert_eq!(procedure_argument("1.5"), ProcedureArg::Number(1.5));
        assert_eq!(procedure_argument("TRUE"), ProcedureArg::Bool(true));
    }
}
