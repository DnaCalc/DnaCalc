//! Static workbook portability joining CalcVBA analysis with DnaCalc's descriptor needs overlay.

use crate::{Cli, Failure, fail, session};
use calc_host::portability::HostKind;
use serde_json::{Value, json};
use std::collections::BTreeMap;

pub(crate) fn inspect(cli: &Cli) -> Result<(Value, u8), Failure> {
    let kinds = match cli.portability_host.as_deref() {
        None => vec![HostKind::Server],
        Some("all") => HostKind::ALL.to_vec(),
        Some(name) => vec![
            HostKind::ALL
                .into_iter()
                .find(|kind| kind.key() == name)
                .ok_or_else(|| fail(format!("unknown portability host {name:?}")))?,
        ],
    };
    let session = session::open_session(cli)?;
    let reports = calc_host_vba::file_portability(session.host(), &kinds)
        .map_err(|error| fail(error.to_string()))?;

    let mut summary_members: BTreeMap<String, (Vec<&'static str>, Vec<&'static str>)> =
        BTreeMap::new();
    for analysis in reports.iter().flatten() {
        for need in &analysis.object_model_needs {
            summary_members
                .entry(need.member.clone())
                .or_insert_with(|| (need.needs.clone(), need.reach.clone()));
        }
    }
    let summary_object_model_needs: Vec<_> = summary_members
        .into_iter()
        .map(|(member, (needs, reach))| json!({ "member": member, "needs": needs, "reach": reach }))
        .collect();

    let profiles: Vec<_> = kinds
        .into_iter()
        .zip(reports)
        .map(|(kind, analysis)| {
            let review = calc_host_vba::portability_review(analysis.as_ref());
            let (runs, may_stop, cannot_run) = calc_host_vba::portability_counts(analysis.as_ref());
            let unknown_references: Vec<_> = analysis
                .as_ref()
                .into_iter()
                .flat_map(|item| calc_host_vba::dormant_references(&item.vba))
                .collect();
            let object_model_needs: Vec<_> = analysis
                .as_ref()
                .into_iter()
                .flat_map(|item| item.object_model_needs.iter())
                .map(|need| {
                    json!({
                        "member": need.member,
                        "needs": need.needs,
                        "reach": need.reach,
                        "verdict": need.verdict,
                    })
                })
                .collect();
            let vba = analysis.as_ref().map(|item| &item.vba);
            json!({
                "host": kind.key(),
                "review": review,
                "counts": {
                    "runs": runs,
                    "may_stop": may_stop,
                    "cannot_run": cannot_run,
                },
                "unknown_references": unknown_references,
                "object_model_needs": object_model_needs,
                "vba": vba,
            })
        })
        .collect();

    let mut report = json!({
        "command": "portability",
        "workbook": cli.book,
        "macro_level": cli.level.key(),
        "formula_needs": "pending (dc-xy16l)",
        "object_model_needs": summary_object_model_needs,
        "profiles": profiles,
    });
    if cli.jit_report {
        report["jit"] = jit(cli, session.host());
    }
    Ok((report, 0))
}

/// Whether the project compiles, and what of it the JIT refuses. Nothing runs. Guarded refuses some type libraries,
/// so `--macro-level unguarded` compiles more projects.
fn jit(cli: &Cli, host: &calc_host::HostState) -> Value {
    let found = calc_host_vba::JitReport::default();
    let runtime = calc_host::automation::HostRuntime::new();
    let placement = calc_host_vba::Placement::new_book_in(&runtime);
    let context = placement.context().clone().with_jit_report(found.clone());
    let policy = cli.level.vba_policy().unwrap_or(calc_host_vba::VbaPolicy::Guarded);
    let grant = calc_host_vba::ProjectGrant::trust_all("dnacalc portability", policy);
    let prepared = calc_host_vba::prepare_file_project_with_events(
        &placement.with_context(context), &grant, host, &cli.book, cli.steps, None, true,
    );
    let declines = found.declines().map(|declines| session::jit_json(&declines));
    match prepared {
        Ok(project) => json!({"project": project.is_some(), "declines": declines}),
        Err(error) => json!({"project": true, "declines": declines, "reason": error.to_string()}),
    }
}

pub(crate) fn text(report: &Value) -> String {
    let mut lines = vec![report["workbook"].as_str().unwrap_or_default().to_owned()];
    lines.push("VBA and object-model descriptor analysis. Formula needs are pending.".into());
    if let Some(jit) = report.get("jit") {
        lines.push(format!("JIT: {jit}"));
    }
    for profile in report["profiles"].as_array().into_iter().flatten() {
        let host = profile["host"].as_str().unwrap_or_default();
        let review = profile["review"].as_str().unwrap_or_default().replace('_', " ");
        lines.push(format!("Host {host} ({review})"));
        let vba = &profile["vba"];
        if vba.is_null() {
            lines.push("  No VBA project".into());
        } else if vba["effects_complete"] == false {
            lines.push("  Procedure effects are incomplete".into());
        }
        for reference in profile["unknown_references"]
            .as_array()
            .into_iter()
            .flatten()
        {
            let name = reference["name"].as_str().unwrap_or_default();
            let guid = reference["guid"].as_str().unwrap_or_default();
            lines.push(
                format!("  Dormant reference {name} {guid}")
                    .trim_end()
                    .to_owned(),
            );
        }
        for need in profile["object_model_needs"]
            .as_array()
            .into_iter()
            .flatten()
        {
            let member = need["member"].as_str().unwrap_or_default();
            let verdict = need["verdict"].as_str().unwrap_or_default();
            lines.push(format!("  Host member {member}  {verdict}"));
        }
        let outside = vba["outside"].as_array().into_iter().flatten();
        let (told, late): (Vec<_>, Vec<_>) =
            outside.partition(|found| !found["class"].is_null() || found["request"] != "call");
        for found in told {
            lines.push(format!("  Outside {}", outside_text(found)));
        }
        if !late.is_empty() {
            // Most are the workbook's own objects held in an Object variable.
            lines.push(format!("  Late bound calls of an object only a run knows: {}", late.len()));
        }
        for entry in vba["procedures"].as_array().into_iter().flatten() {
            let module = entry["module"].as_str().unwrap_or_default();
            let procedure = entry["procedure"].as_str().unwrap_or_default();
            let status = entry["status"]
                .as_str()
                .unwrap_or_default()
                .replace('_', " ");
            lines.push(format!("  {module}.{procedure}  {status}"));
        }
    }
    lines.join("\n")
}

/// One request about an object outside the project, such as `create DAO.DBEngine.120, early bound:
/// error 429 (linux has no such class); Module1 line 3`.
fn outside_text(found: &Value) -> String {
    let word = |key: &str| found[key].as_str().unwrap_or_default().replace('_', " ");
    let mut text = match (found["class"].as_str(), found["member"].as_str()) {
        (Some(class), Some(member)) => format!("{} {class}.{member}", word("request")),
        (Some(class), None) => format!("{} {class}", word("request")),
        (None, Some(member)) => format!("{} .{member}", word("request")),
        (None, None) => word("request"),
    };
    match found["early"].as_bool() {
        Some(true) => text.push_str(", early bound"),
        Some(false) => text.push_str(", late bound"),
        None => {}
    }
    text.push_str(": ");
    match (found["error"].as_i64(), found["route"].as_str()) {
        (Some(number), _) => text.push_str(&format!("error {number}")),
        (None, Some(route)) => text.push_str(&route.replace('_', " ")),
        (None, None) if found["support"] == "reject" => text.push_str("not available"),
        (None, None) => text.push_str("not known before a run"),
    }
    if let Some(reason) = found["reason"].as_str() {
        text.push_str(&format!(" ({reason})"));
    }
    let sites: Vec<String> = found["sites"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|site| {
            let module = site["module"].as_str().unwrap_or_default();
            site["line"].as_u64().map_or_else(|| module.to_owned(), |line| format!("{module} line {line}"))
        })
        .collect();
    format!("{text}; {}", sites.join(", "))
}
