//! The DNA Calc workspace's repository tooling, run as `cargo xtask <command>` through the alias
//! in `.cargo/config.toml`.
//!
//! `cargo xtask accept --id <bead> --platform windows|linux|wasm|excel [--require-all]` runs the
//! architecture checks, then the acceptance cases that the per-package `acceptance.json`
//! manifests register for the bead on that platform, and writes a machine-readable receipt
//! (`accept.rs`).
//!
//! `cargo xtask ci windows|linux|wasm|licenses|desktop` is the one command each CI job runs: the
//! package tests of one target (natively, or under wasm-bindgen-test-runner for Chrome and
//! Firefox) with a machine-readable executed-target manifest, the dependency source and license
//! check, or a release build of the native-only packages, which packages nothing until `dc-x704`
//! (`ci.rs`). `cargo xtask ci-audit --require-executed-targets windows,linux,wasm (--run <id> |
//! --from <dir>)... [--allow-dirty]` merges those manifests and fails unless every portable package
//! and both app cores were built and had their test harness run on each required target, from a
//! clean tree unless `--allow-dirty` (`ci_audit.rs`).
//!
//! `cargo xtask check` runs the light per-commit checks. `--dependents` includes dependent
//! packages; `cargo xtask nightly` is the nightly build on dna-koderbot.
//! `cargo xtask sweep` runs structural checks and browser tests at milestones.
//!
//! `cargo xtask evidence verify [--all | --sample N] [--seed S]` and `cargo xtask evidence restore
//! <dir> [--sample N] [--seed S]` run the evidence repository's own `archive-evidence.py` over the
//! backup of OxFunc's smart-fuzzer evidence, after printing how the checkout compares with the
//! pinned commit, and exit with its exit code (`evidence.rs`); `cargo xtask evidence labels
//! [--write]` recomputes the acquisition labels of `migration/evidence/oxfunc-smart-fuzzer.json`
//! and prints how the record differs or writes them into it (`evidence_labels.rs`).
//!
//! `cargo xtask witness judge [--func F] [--bank pinned|full]` judges calc-func function by
//! function, bit for bit, on Excel's readings (the pinned sets under `crates/calc-func/tests/witnesses`
//! or every bank of the evidence repository) and rewrites `crates/calc-func/witness-status.tsv`;
//! `cargo xtask witness pin` writes the pinned sets from the full banks, and `cargo xtask witness
//! read --func F` takes new readings of a pinned set's rows on this host's Excel (`witness.rs`,
//! dc-ymjf.2 and dc-ymjf.3).
//!
//! `cargo xtask excel-hangs status | questions --not-on <Excel version> --out <set.json> | record --how <how>
//! <answered set.json>` keeps the list of formulas that hang or end Excel, `crates/calc-func/excel-hangs.json`, with
//! a reading for each Excel version they were asked on (`excel_hangs.rs`, dc-gev3i.2).
//!
//! `cargo xtask verdict --capture <file> --results <file> --evaluations <file> --out <file>
//! [--evidence <record>] [--exact-target <excel build>,<channel>,<compatibility>,<numeric
//! environment>]` judges a canonical CaptureRecord, result set and evaluation record through
//! calc-verdict, the one verdict path, and writes the CellVerdict report (`verdict.rs`).
//!
//! `cargo xtask compare --fixture <xlsx> --capture <capture.json> --out <dir> [--exact-target
//! ...]` opens the workbook through calc-host, recalculates and projects it, judges every formula
//! cell of the capture's inventory through calc-verdict against an evaluation record built from
//! the evaluator's own reports, classifies every cell, and writes `report.json`,
//! `evaluations.json` and `triage.json` with a one-screen summary (`compare.rs`,
//! `compare_triage.rs`).
//!
//! `cargo xtask capture --fixture <xlsx|xlsm> --out <capture.json> [--timeout <s>] [--case <id>]
//! [--verdict <report.json>] ...` takes one live capture through calc-oracle-excel, the one Excel
//! capture adapter, writes the CaptureRecord version 2 and, with `--verdict`, the verdict record of
//! its file-cache replay (`capture.rs`). It needs Excel on Windows; on the owner's machine any
//! agent may run it (AGENTS.md, Excel on this machine). `cargo xtask capture --pending [--list]`
//! takes every committed oracle capture, or section capture, that is missing or no longer of what
//! it captured, and `--split` writes a sectioned oracle's section captures from a capture of the
//! whole workbook (`pending.rs`, `oracle_cases.rs`).
//!
//! `cargo xtask corpus [<dir>] [--oracle] [--out <dir>] [--cache <dir>] [--import
//! <capture.json>]... [--no-capture] [--timeout <s>]` compares every workbook of a folder, and with
//! `--oracle` the oracle workbooks committed here, with Excel: each captured once and cached
//! outside the repository by workbook hash and Excel build, compared by a debug `cargo xtask
//! compare` process by default (`--release` for speed), and summarised in `summary.md` and `summary.json` with the failures grouped
//! by root cause across the corpus (`corpus.rs`, `corpus_summary.rs`).
//!
//! `cargo xtask scenario [--case <name>]... [--root <dir>] [--out <dir>] [--record]` replays the
//! engine corpus's step scripts (`crates/calc-host/tests/fixtures/engine`) in DNA Calc through
//! calc-host's session, compares the whole workbook after the open and after every step with the
//! committed Excel readings, and prints the counts per case and per step kind
//! (`tools/workbook-cases`, dc-h97ny).
//!
//! `cargo xtask workbook-fuzz [--cover] run [--seconds <s>] [--jobs <n>] [--seed <n>] [--out <dir>]`
//! makes random workbooks and edits and checks what must hold of every workbook, without Excel
//! (`workbook_fuzz.rs`, docs/design/workbook-fuzzer.md).
//!
//! `cargo xtask ui-fuzz run [--seconds <s>] [--seed <n>] [--out <dir>] | check <case.json>...` sends random
//! things a person does in a view to the workbook host and checks the rules every view keeps
//! (`tools/ui-fuzz`, docs/design/front-end/UI_RULES.md).
//!
//! `cargo xtask planted-faults list | run [--cover] [--seconds <s>] [--jobs <n>] [--seed <n>]... [--out <dir>]
//! [<fault>...]` puts repaired faults back, one at a time and in a copy of the sources, and measures whether the
//! workbook fuzzer finds them (`planted_faults.rs`, tools/planted-faults/README.md).
//!
//! `cargo xtask bench <dir> [--runs <n>] [--out <dir>] [--cache <dir>] [--edit
//! <workbook>=<sheet>!<cell>]... [--excel] [--no-dna] [--timeout <s>]` times DNA Calc's open, full
//! rebuild, full recalculation and a one-cell edit's recalculation of every workbook of a folder,
//! each run in its own perf-profile process through calc-host, and with `--excel` Excel's own open,
//! `CalculateFullRebuild`, `CalculateFull` and the same edit in an isolated Excel instance, with
//! peak memory and the machine's load, writing the medians and spreads to `bench.md` and every
//! sample to `bench.json` (`bench.rs`, bead dc-10d9).
//!
//! `cargo xtask app bundle onecalc|calc [--out <dir>]` builds DNA OneCalc's or DNA Calc's browser
//! bundle (the app's wasm entry through wasm-bindgen, and its page) into a folder, and `cargo xtask
//! app smoke onecalc|calc [--bundle <dir>] [--browser chromium|firefox] [--workbook <file> [--edit
//! <sheet>!<cell>=<text>]]` serves it on 127.0.0.1 and drives it in headless Chrome and Firefox
//! through WebDriver, failing on a wrong answer or any panic or uncaught error the page records
//! (`app.rs`); `cargo xtask onecalc bundle|smoke` is the same for DNA OneCalc.
//!
//! `cargo xtask site pack|serve|smoke|verify|publish|status|rollback onecalc|calc ...` packs an
//! app's release for dnacalc.com (hashed assets, build.json, LICENSE and third-party notices, the
//! tar the host receives), serves and smoke-tests it under the site's headers, verifies a served
//! site against its build.json, and gives the owner the publish, status and rollback commands
//! (`site.rs`, dc-ysl).
//!
//! Native only: it drives cargo and git on Windows and Linux hosts, and it refuses to compile for
//! wasm32.

#[cfg(target_arch = "wasm32")]
compile_error!(
    "xtask-harness is native-only and must not be built for wasm32; portable and browser builds exclude it"
);

#[cfg(not(target_arch = "wasm32"))]
mod accept;
#[cfg(not(target_arch = "wasm32"))]
mod app;
#[cfg(not(target_arch = "wasm32"))]
use xtask::arch;
// The bench command times Excel through calc-oracle-excel, like the capture command.
#[cfg(not(target_arch = "wasm32"))]
mod bench;
// The collation command asks Windows for sort keys (dc-zsn.1).
#[cfg(not(target_arch = "wasm32"))]
mod collation;
#[cfg(not(target_arch = "wasm32"))]
mod fidelity;
mod fidelity_parts;
// calc-oracle-excel, which the capture command calls, is not a dependency of a wasm32 build of
// xtask (it refuses wasm32 itself), so neither is this command: such a build then fails through
// xtask's own refusal alone, and compiles when that refusal is disabled.
#[cfg(not(target_arch = "wasm32"))]
mod capture;
#[cfg(not(target_arch = "wasm32"))]
use xtask::cargo;
#[cfg(not(target_arch = "wasm32"))]
use xtask::check;
#[cfg(not(target_arch = "wasm32"))]
mod capture_select;
#[cfg(not(target_arch = "wasm32"))]
mod ci;
#[cfg(not(target_arch = "wasm32"))]
mod ci_audit;
#[cfg(not(target_arch = "wasm32"))]
mod classify;
#[cfg(not(target_arch = "wasm32"))]
mod compare;
#[cfg(not(target_arch = "wasm32"))]
mod compare_inventory;
#[cfg(not(target_arch = "wasm32"))]
mod compare_minimize;
#[cfg(not(target_arch = "wasm32"))]
mod compare_saved;
mod compare_site;
#[cfg(not(target_arch = "wasm32"))]
mod compare_triage;
#[cfg(not(target_arch = "wasm32"))]
mod formula_shapes;
#[cfg(not(target_arch = "wasm32"))]
mod linked_workbooks;
#[cfg(not(target_arch = "wasm32"))]
mod name_tables;
#[cfg(not(target_arch = "wasm32"))]
mod trusted_code;
#[cfg(not(target_arch = "wasm32"))]
mod tuned;
// The corpus command takes captures through calc-oracle-excel, like the capture command.
// The view contract's generated reference and its check (dc-gu3wk).
#[cfg(not(target_arch = "wasm32"))]
mod contract_reference;
/// `cargo xtask skin-reference`: the four document schemas and the published catalogue (dc-ceqxn).
mod skin_reference;
// Excel's object model as a C# project for add-ins without COM (dc-4oxcr).
#[cfg(not(target_arch = "wasm32"))]
mod cpp_library;
mod interop_library;
#[cfg(not(target_arch = "wasm32"))]
mod object_library;

#[cfg(not(target_arch = "wasm32"))]
mod corpus;
#[cfg(not(target_arch = "wasm32"))]
mod corpus_batch;
#[cfg(not(target_arch = "wasm32"))]
mod corpus_summary;
#[cfg(not(target_arch = "wasm32"))]
mod differences;
#[cfg(not(target_arch = "wasm32"))]
mod evidence;
#[cfg(not(target_arch = "wasm32"))]
mod evidence_labels;
#[cfg(not(target_arch = "wasm32"))]
mod legacy;
/// `cargo xtask office-controls`: Excel's built-in controls from Microsoft's published list (dc-xsjc1).
#[cfg(not(target_arch = "wasm32"))]
mod office_controls;
#[cfg(not(target_arch = "wasm32"))]
use xtask::licence;
#[cfg(not(target_arch = "wasm32"))]
mod manifest;
// The oracle workbooks' committed captures, which the capture and corpus commands read.
#[cfg(not(target_arch = "wasm32"))]
mod oracle_cases;
#[cfg(not(target_arch = "wasm32"))]
mod owners;
// `cargo xtask capture --pending` and `--split`, through calc-oracle-excel.
#[cfg(not(target_arch = "wasm32"))]
mod pending;
/// The platform class of a judge or batch run (PF.3, dc-cnd41).
#[cfg(not(target_arch = "wasm32"))]
mod platform;
#[cfg(not(target_arch = "wasm32"))]
use xtask::rust_source;
#[cfg(not(target_arch = "wasm32"))]
mod package;
#[cfg(not(target_arch = "wasm32"))]
mod site;
#[cfg(not(target_arch = "wasm32"))]
mod sweep;
#[cfg(not(target_arch = "wasm32"))]
mod vba_case;
#[cfg(not(target_arch = "wasm32"))]
mod verdict;
// The witness command reads Excel through calc-oracle-excel, like the capture command.
#[cfg(not(target_arch = "wasm32"))]
mod planted_faults;
#[cfg(not(target_arch = "wasm32"))]
mod witness;
#[cfg(not(target_arch = "wasm32"))]
mod workbook_fuzz;
// `cells ask`: a list of formulas put to Excel and to this build (dc-gev3i).
#[cfg(not(target_arch = "wasm32"))]
mod cell_ask;
#[cfg(not(target_arch = "wasm32"))]
mod cell_book;
// `cells versions`: Excel's answers held against those of other Excel versions (dc-ztvv.26).
#[cfg(not(target_arch = "wasm32"))]
mod cell_versions;
#[cfg(not(target_arch = "wasm32"))]
mod excel_hangs;
// The question and answer of one formula in one workbook, with every way the service fails (dc-zqans).
#[cfg(not(target_arch = "wasm32"))]
mod cell_service;
// `cells work`: one function from questions to a landed repair (dc-zqans).
#[cfg(not(target_arch = "wasm32"))]
mod cell_never;
#[cfg(not(target_arch = "wasm32"))]
mod cell_work;
// Cell-context witnesses: layouts judged in a real sheet (dc-483v).
#[cfg(not(target_arch = "wasm32"))]
mod cell_context;
// Smart fuzzer: deterministic, code-steered, Excel-compared sweeps (dc-ztvv.21).
#[cfg(not(target_arch = "wasm32"))]
mod fuzz;

#[cfg(not(target_arch = "wasm32"))]
use std::process::ExitCode;

#[cfg(not(target_arch = "wasm32"))]
fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.split_first() {
        Some((command, rest)) if command == "accept" => accept::run(rest),
        Some((command, rest)) if command == "check" => check::run(rest),
        Some((command, rest)) if command == "nightly" => xtask::nightly::run(rest),
        Some((command, rest)) if command == "health" => xtask::health::run(rest),
        Some((command, rest)) if command == "sweep" => sweep::run(rest),
        Some((command, rest)) if command == "name-tables" => name_tables::run(rest),
        Some((command, rest)) if command == "contract-reference" => contract_reference::run(rest),
        Some((command, rest)) if command == "skin-reference" => skin_reference::run(rest),
        Some((command, rest)) if command == "object-library" => object_library::run(rest),
        Some((command, rest)) if command == "office-controls" => office_controls::run(rest),
        Some((command, rest)) if command == "ci" => ci::run(rest),
        Some((command, rest)) if command == "ci-audit" => ci_audit::run(rest),
        Some((command, rest)) if command == "evidence" => evidence::run(rest),
        Some((command, rest)) if command == "verdict" => verdict::run(rest),
        Some((command, rest)) if command == "compare" => compare::run(rest),
        Some((command, rest)) if command == "handbook-coverage" => corpus::coverage::run(rest),
        Some((command, rest)) if command == "app" => app::run(rest),
        Some((command, rest)) if command == "onecalc" => app::run_onecalc(rest),
        Some((command, rest)) if command == "site" => site::run(rest),
        Some((command, rest)) if command == "package" => package::run(rest),
        Some((command, rest)) if command == "tuned" => tuned::run(rest),
        Some((command, rest)) if tuned::is_rustc(command) => tuned::rustc(command, rest),
        Some((command, rest)) if command == "release" => site::downloads::run(rest),
        #[cfg(not(target_arch = "wasm32"))]
        Some((command, rest)) if command == "witness" => witness::run(rest),
        Some((command, rest)) if command == "vba-case" => vba_case::run(rest),
        #[cfg(not(target_arch = "wasm32"))]
        Some((command, rest)) if command == "fuzz" => fuzz::run(rest),
        #[cfg(not(target_arch = "wasm32"))]
        Some((command, rest)) if command == "cells" => cell_context::run(rest),
        #[cfg(not(target_arch = "wasm32"))]
        Some((command, rest)) if command == "differences" => differences::run(rest),
        #[cfg(not(target_arch = "wasm32"))]
        Some((command, rest)) if command == "excel-hangs" => excel_hangs::run(rest),
        #[cfg(not(target_arch = "wasm32"))]
        Some((command, rest)) if command == "capture" => capture::run(rest),
        #[cfg(not(target_arch = "wasm32"))]
        Some((command, rest)) if command == "corpus" => corpus::run(rest),
        #[cfg(not(target_arch = "wasm32"))]
        Some((command, rest)) if command == "scenario" => workbook_cases::scenario::run(rest),
        #[cfg(not(target_arch = "wasm32"))]
        Some((command, rest)) if command == "workbook-fuzz" => workbook_fuzz::run(rest),
        #[cfg(not(target_arch = "wasm32"))]
        Some((command, rest)) if command == "ui-fuzz" => workbook_fuzz::run_ui(rest),
        #[cfg(not(target_arch = "wasm32"))]
        Some((command, rest)) if command == "planted-faults" => planted_faults::run(rest),
        #[cfg(not(target_arch = "wasm32"))]
        Some((command, rest)) if command == "classify" => classify::run(rest),
        #[cfg(not(target_arch = "wasm32"))]
        Some((command, rest)) if command == "capture-select" => capture_select::run(rest),
        #[cfg(not(target_arch = "wasm32"))]
        Some((command, rest)) if command == "bench" => bench::run(rest),
        #[cfg(not(target_arch = "wasm32"))]
        Some((command, rest)) if command == "fidelity" => fidelity::run(rest),
        #[cfg(not(target_arch = "wasm32"))]
        Some((command, rest)) if command == "collation" => collation::run(rest),
        _ => {
            #[allow(unused_mut)]
            let mut usages = vec![
                accept::USAGE,
                check::USAGE,
                xtask::nightly::USAGE,
                xtask::health::USAGE,
                sweep::USAGE,
                name_tables::USAGE,
                contract_reference::USAGE,
                skin_reference::USAGE,
                office_controls::USAGE,
                ci::USAGE,
                ci_audit::USAGE,
                evidence::USAGE,
                verdict::USAGE,
                compare::USAGE,
                corpus::coverage::USAGE,
                app::USAGE,
                site::USAGE,
                package::USAGE,
                tuned::USAGE,
                site::downloads::USAGE,
            ];
            #[cfg(not(target_arch = "wasm32"))]
            usages.push(capture::USAGE);
            #[cfg(not(target_arch = "wasm32"))]
            usages.push(corpus::USAGE);
            #[cfg(not(target_arch = "wasm32"))]
            usages.push(workbook_cases::scenario::USAGE);
            #[cfg(not(target_arch = "wasm32"))]
            usages.push(workbook_fuzz::USAGE);
            usages.push(workbook_fuzz::UI_USAGE);
            #[cfg(not(target_arch = "wasm32"))]
            usages.push(planted_faults::USAGE);
            #[cfg(not(target_arch = "wasm32"))]
            usages.push(classify::USAGE);
            #[cfg(not(target_arch = "wasm32"))]
            usages.push(capture_select::USAGE);
            #[cfg(not(target_arch = "wasm32"))]
            usages.push(bench::USAGE);
            #[cfg(not(target_arch = "wasm32"))]
            usages.push(bench::GROWTH_USAGE);
            usages.push(bench::SURFACE_USAGE);
            usages.push(bench::MODELS_USAGE);
            #[cfg(not(target_arch = "wasm32"))]
            usages.push(fidelity::USAGE);
            #[cfg(not(target_arch = "wasm32"))]
            usages.push(collation::USAGE);
            #[cfg(not(target_arch = "wasm32"))]
            usages.push(witness::USAGE);
            #[cfg(not(target_arch = "wasm32"))]
            usages.push(vba_case::USAGE);
            #[cfg(not(target_arch = "wasm32"))]
            usages.push(fuzz::USAGE);
            #[cfg(not(target_arch = "wasm32"))]
            usages.push(excel_hangs::USAGE);
            eprintln!(
                "xtask: unknown or missing command {args:?}\n{}",
                usages.join("\n")
            );
            ExitCode::from(2)
        }
    }
}

#[cfg(target_arch = "wasm32")]
fn main() {}

#[cfg(windows)]
#[unsafe(no_mangle)]
pub unsafe extern "system" fn MdCallBack12(
    function: i32,
    count: i32,
    args: *const *mut calc_xll_abi::XlOper12,
    result: *mut calc_xll_abi::XlOper12,
) -> i32 {
    unsafe { calc_xll_host::dispatch(function, count, args, result) }
}
