//! The Add-in Cabinet and Stage on a command line (dc-svxa0), for a host with no window: Linux,
//! where an add-in is a shared object the portable loader loads. `--xll FILE` (repeatable) loads
//! add-ins, each `--formula TEXT` is evaluated with the stage watching, and the report lists every
//! registered function with its registration and every native call of each formula. It sends the
//! same requests the page sends to the same [`Host`].
use crate::addins::Addins;
use crate::host::{Files, Host};
use dna_onecalc::port::{Reply, Request};
use dna_onecalc::skin::{
    BoundaryCall, BoundaryOutcome, FormulaAnswer, FormulaQuery, ProviderCatalog, Stage, Trial,
};
use std::fmt::Write as _;
use std::path::PathBuf;

/// No dialogs: every path comes from the command line.
struct NoDialogs;

impl Files for NoDialogs {
    fn choose_open(&mut self) -> Result<Option<(String, Vec<u8>)>, String> {
        Ok(None)
    }
    fn choose_save(&mut self, _suggested: &str, _bytes: &[u8]) -> Result<Option<String>, String> {
        Ok(None)
    }
    fn choose_addin(&mut self) -> Result<Option<PathBuf>, String> {
        Ok(None)
    }
}

pub(crate) const USAGE: &str = "usage: dna-onecalc-desktop --xll FILE [--xll FILE]... [--formula TEXT]...\n\
Loads native add-ins through the portable loader, lists the functions they register with their\n\
registrations, and shows each formula's native calls crossing the add-in boundary.";

/// The cabinet as text: one block per registered function.
pub(crate) fn cabinet_text(catalogue: &ProviderCatalog) -> String {
    let mut text = String::new();
    for library in &catalogue.libraries {
        let _ = writeln!(text, "add-in {} ({})", library.path, library.sha256);
    }
    for function in &catalogue.functions {
        let _ = writeln!(text, "\n{}", function.signature);
        if !function.description.is_empty() {
            let _ = writeln!(text, "  {}", function.description);
        }
        let Some(registration) = &function.provenance else {
            let _ = writeln!(text, "  from {}", function.origin);
            continue;
        };
        let _ = writeln!(
            text,
            "  from {}, procedure {}, type text {}, registration {}{}",
            registration.library,
            registration.procedure,
            registration.type_text,
            registration.registration,
            if registration.category.is_empty() { String::new() } else { format!(", category {}", registration.category) },
        );
        if !registration.traits.is_empty() {
            let _ = writeln!(text, "  {}", registration.traits.join(", "));
        }
        let _ = writeln!(text, "  returns {} as {}", registration.result.code, registration.result.crosses_as);
        for parameter in &registration.parameters {
            let _ = writeln!(
                text,
                "  {} {} as {}{}",
                parameter.kind.code,
                parameter.name,
                parameter.kind.crosses_as,
                if parameter.description.is_empty() { String::new() } else { format!(": {}", parameter.description) },
            );
        }
    }
    text
}

fn call_text(text: &mut String, call: &BoundaryCall) {
    let _ = writeln!(
        text,
        "  call {} (procedure {}, type text {}){}",
        call.function,
        call.procedure,
        call.type_text,
        if call.worker { ", on a calculation worker" } else { "" }
    );
    for (index, argument) in call.arguments.iter().enumerate() {
        let steps = if argument.steps.is_empty() { String::new() } else { format!(" [{}]", argument.steps.join(", ")) };
        match &argument.passed {
            Some(passed) => {
                let _ = writeln!(
                    text,
                    "    argument {} ({}): given {}{steps} -> crossed as {}: {passed}",
                    index + 1,
                    argument.code,
                    argument.given,
                    argument.wire
                );
            }
            None => {
                let _ = writeln!(
                    text,
                    "    argument {} ({}): given {}{steps} -> did not cross",
                    index + 1,
                    argument.code,
                    argument.given
                );
            }
        }
    }
    for callback in &call.callbacks {
        let _ = writeln!(
            text,
            "    callback {} with {} operands -> status {}",
            callback.name, callback.count, callback.status
        );
    }
    if call.callbacks_dropped > 0 {
        let _ = writeln!(text, "    and {} more callbacks", call.callbacks_dropped);
    }
    let _ = match &call.outcome {
        BoundaryOutcome::Returned { wire, returned, value, release } => {
            let coerced = if returned == value { String::new() } else { format!(", which the formula receives as {value}") };
            let released = if release.is_empty() { String::new() } else { format!("; released by {release}") };
            writeln!(text, "    returned {} as {wire}: {returned}{coerced}{released}", call.result_code)
        }
        BoundaryOutcome::NotEntered { argument, value } => writeln!(
            text,
            "    not entered: argument {} does not convert to its declared type; the formula receives {value}",
            argument + 1
        ),
        BoundaryOutcome::Unavailable { value } => {
            writeln!(text, "    not entered: the registration is closed; the formula receives {value}")
        }
        BoundaryOutcome::Refused { entered, why } => writeln!(
            text,
            "    refused {}: {why}",
            if *entered { "after the function ran" } else { "before entry" }
        ),
        BoundaryOutcome::Discarded => writeln!(
            text,
            "    discarded: a callback answered xlretUncalced, so the formula is evaluated again after its producer"
        ),
        BoundaryOutcome::Pending => {
            writeln!(text, "    pending: the function took its asynchronous handle; the value arrives through xlAsyncReturn")
        }
    };
}

/// One formula's stage as text.
pub(crate) fn stage_text(formula: &str, stage: &Stage) -> String {
    let mut text = format!("\n{formula} = {}\n", stage.result);
    if stage.calls.is_empty() {
        text.push_str("  no native add-in call\n");
    }
    for call in &stage.calls {
        call_text(&mut text, call);
    }
    text
}

/// Runs the command line and returns its report.
pub(crate) fn run(arguments: &[String]) -> Result<String, String> {
    let (mut xlls, mut formulas) = (Vec::new(), Vec::new());
    let mut arguments = arguments.iter();
    while let Some(argument) = arguments.next() {
        match argument.as_str() {
            "--xll" => xlls.push(arguments.next().ok_or("--xll needs a path")?.clone()),
            "--formula" => formulas.push(arguments.next().ok_or("--formula needs text")?.clone()),
            "--help" => return Ok(USAGE.to_owned()),
            other => return Err(format!("unknown argument {other}\n{USAGE}")),
        }
    }
    if xlls.is_empty() {
        return Err(USAGE.to_owned());
    }
    let (session, set) = crate::addins::session_and_addins("Sheet1")?;
    let mut host = Host::new(session, NoDialogs, Addins::new(set));
    for path in xlls {
        if let Reply::Refused { message } = host.handle(Request::LoadAddin { path, expected_hash: None }) {
            return Err(message);
        }
    }
    let Reply::SkinFormula(Ok(FormulaAnswer::Providers(catalogue))) =
        host.handle(Request::SkinFormula(FormulaQuery::Providers))
    else {
        return Err("the host did not list its functions".into());
    };
    let mut report = cabinet_text(&catalogue);
    for formula in formulas {
        let trial = Trial { formula: formula.clone(), ..Trial::default() };
        match host.handle(Request::SkinFormula(FormulaQuery::Stage(trial))) {
            Reply::SkinFormula(Ok(FormulaAnswer::Stage(stage))) => report.push_str(&stage_text(&formula, &stage)),
            other => return Err(format!("{formula}: {other:?}")),
        }
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    /// Native-only: dlopens the demo add-in through the portable loader.
    #[test]
    fn the_command_line_lists_the_cabinet_and_shows_each_formula_on_the_stage() {
        let deps = std::env::current_exe().unwrap().parent().unwrap().to_owned();
        let built = [deps.join("libcalc_xll_demo.so"), deps.parent().unwrap().join("libcalc_xll_demo.so")]
            .into_iter()
            .find(|path| path.is_file())
            .expect("cargo builds libcalc_xll_demo.so beside the tests");
        assert_eq!(calc_xll_demo::NAME, "DNA Calc demo add-in");
        // The host loads files named as add-ins are.
        let dir = std::env::temp_dir().join(format!("dna-onecalc-cli-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let addin = dir.join("dna-demo.xll");
        std::fs::copy(built, &addin).unwrap();
        let arguments: Vec<String> = [
            "--xll",
            addin.to_str().unwrap(),
            "--formula",
            "=DnaSparkline({1,2,3})",
            "--formula",
            "=DnaMixColour(\"#000000\",\"#FFFFFF\",\"x\")",
        ]
        .map(str::to_owned)
        .into();
        let report = super::run(&arguments).unwrap();
        for line in [
            "DnaMixColour(first, second, share)",
            "  from dna-demo.xll, procedure DnaMixColour, type text QC%C%B, registration 2, category DNA Calc demo",
            "  returns Q as XLOPER12 *",
            "  C% first as wchar_t * (null-terminated): The colour at share 0.",
            "=DnaSparkline({1,2,3}) = ▁▅█",
            "    argument 1 (Q): given array of 1 rows and 3 columns: 1, 2, 3 -> crossed as xltypeMulti: array of 1 rows and 3 columns: 1, 2, 3",
            "    callback MIN with 1 operands -> status 0",
            "    returned Q as xltypeStr: \"▁▅█\"",
            "=DnaMixColour(\"#000000\",\"#FFFFFF\",\"x\") = #VALUE!",
            "    argument 3 (B): given \"x\" -> did not cross",
            "    not entered: argument 3 does not convert to its declared type; the formula receives #VALUE!",
        ] {
            assert!(report.lines().any(|have| have == line), "missing {line:?} in:\n{report}");
        }
        assert!(super::run(&["--xll".into(), "/nonexistent/none.xll".into()]).is_err());
        assert!(super::run(&[]).unwrap_err().starts_with("usage:"));
    }
}
