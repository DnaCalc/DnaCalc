//! `cargo xtask cells ask BATCH`: asks Excel and this build the same formulas and prints where the
//! answers differ. With `--keep NAME` the questions and Excel's answers become a permanent test.
//!
//! A batch is a text file:
//!
//! ```text
//! # a comment
//! A1 = 3
//! A2 = "text"
//! A3 = TRUE
//! A4 = =1/0
//! =SUM(A1:A3)
//! ```
//!
//! The assignments fill sheet `D` apart from AC1; each line that starts with `=` is entered at
//! `D!AC1` of a workbook of its own ([`crate::cell_service`]). A cell-context set (`.json`) of one layout with one sheet works too.
//!
//! Excel is asked once for each formula over the same cells: its answers are saved after every
//! request in `BATCH.answers.json`, an answered cell-context set, so a stopped run continues.
//!
//! A formula that keeps Excel busy past its deadline costs an Excel restart, and after six of
//! those in an hour the service refuses everyone's questions. Excel can also be stuck on a formula it
//! answers at once when it is asked again, so a formula is asked once more, and at the second missed
//! deadline it is written to `slow-formulas.txt` beside the kept sets and never sent again.
use crate::cargo::Workspace;
use crate::cell_context::{
    ANSWERS, CASES, DEEP_STACK, FORMAT, a1, evaluate, recorded_clock, recorded_locale,
    spill_unread,
};
use crate::fuzz::cluster::RowOutcome;
use crate::cell_service::{Failure, Question, ask};
use crate::fuzz::oracle::{answer_to_encoded, connect_client};
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;
use touchstone_client::{Answer, Client, ProbeAnswer};

pub const USAGE: &str =
    "cargo xtask cells ask <batch.txt|set.json> [--excel | --ours] [--all] [--keep NAME]";
pub(crate) const SLOW: &str = "slow-formulas.txt";
pub(crate) const ANCHOR: &str = "AC1";
/// How long one request may wait. The shared Excel can be busy with other people's questions for
/// many minutes, and waiting for a turn says nothing about a formula.
pub(crate) const QUEUE: Duration = Duration::from_secs(3600);
/// Questions sent at once.
pub(crate) const TOGETHER: usize = 10;
/// Functions that read files, the web or other programs. The shared Excel is never asked them.
pub(crate) const OUTSIDE: [&str; 13] = [
    "CALL",
    "COPILOT",
    "DETECTLANGUAGE",
    "IMAGE",
    "IMPORTCSV",
    "IMPORTTEXT",
    "PY",
    "REGISTER.ID",
    "RTD",
    "SQL.REQUEST",
    "STOCKHISTORY",
    "TRANSLATE",
    "WEBSERVICE",
];

struct Options {
    batch: PathBuf,
    excel: bool,
    ours: bool,
    all: bool,
    keep: Option<String>,
}

fn parse(args: &[String]) -> Result<Options, String> {
    let (mut batch, mut keep) = (None, None);
    let (mut excel, mut ours, mut all) = (true, true, false);
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--excel" => ours = false,
            "--ours" => excel = false,
            "--all" => all = true,
            "--keep" => keep = Some(it.next().ok_or("--keep needs a name")?.clone()),
            flag if flag.starts_with("--") => return Err(format!("unknown argument {flag}")),
            path if batch.is_none() => batch = Some(PathBuf::from(path)),
            other => return Err(format!("one batch at a time: {other}")),
        }
    }
    if !excel && !ours {
        return Err("--excel and --ours exclude each other".to_owned());
    }
    if keep.as_ref().is_some_and(|name| {
        name.is_empty()
            || !name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
    }) {
        return Err("--keep takes a name of letters, digits, '.', '_' and '-'".to_owned());
    }
    Ok(Options {
        batch: batch.ok_or("a batch file is required")?,
        excel,
        ours,
        all,
        keep,
    })
}

/// The witness form of a cell written in a batch (`3`, `"text"`, `TRUE`, `=1/0`).
fn cell_form(text: &str) -> Result<String, String> {
    let text = text.trim();
    if text.starts_with('=') {
        return Ok(text.to_owned());
    }
    if let Some(inner) = text
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
    {
        return Ok(format!("text:{}", inner.replace("\"\"", "\"")));
    }
    match text {
        "TRUE" => Ok("logical:true".to_owned()),
        "FALSE" => Ok("logical:false".to_owned()),
        _ => text
            .parse::<f64>()
            .ok()
            .filter(|number| number.is_finite())
            .map(|number| format!("0x{:016x}", number.to_bits()))
            .ok_or_else(|| format!("{text}: not a number, \"text\", TRUE, FALSE or =formula")),
    }
}

/// The cells and the formulas (each once, in order) of a batch text.
pub(crate) fn read_text(text: &str) -> Result<(Map<String, Value>, Vec<String>), String> {
    let (mut cells, mut formulas, mut seen) = (Map::new(), Vec::new(), BTreeSet::new());
    for (number, line) in text.lines().enumerate() {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('=') {
            let formula = line.trim_end().to_owned();
            if seen.insert(formula.clone()) {
                formulas.push(formula);
            }
            continue;
        }
        let (cell, value) = line
            .split_once(" = ")
            .filter(|(cell, _)| a1(cell).is_some())
            .ok_or_else(|| {
                format!(
                    "line {}: not `A1 = value`, a formula or a comment: {line}",
                    number + 1
                )
            })?;
        if cell == ANCHOR {
            return Err(format!(
                "line {}: every formula is entered at {ANCHOR}: keep it empty",
                number + 1
            ));
        }
        let form = cell_form(value).map_err(|why| format!("line {}: {why}", number + 1))?;
        cells.insert(cell.to_owned(), Value::from(form));
    }
    // The service fills the sheet as one block from the first to the last cell: A1048576 and XFC1
    // on one sheet stopped two Excel workers for an hour, and A1048576 beside nine columns took each
    // formula past the time limit, six of which stop every batch for an hour (2026-12-17).
    let at: Vec<(u32, u32)> = cells.keys().filter_map(|cell| a1(cell)).collect();
    let span = |of: fn(&(u32, u32)) -> u32| {
        let (first, last) = (at.iter().map(of).min(), at.iter().map(of).max());
        u64::from(last.zip(first).map_or(0, |(last, first)| last - first + 1))
    };
    let block = span(|cell| cell.0) * span(|cell| cell.1);
    if block > 2_000_000 {
        return Err(format!("the cells span a block of {block}: ask the far rows and the far columns in two batches"));
    }
    Ok((cells, formulas))
}

/// The cells and formulas of a cell-context set with one layout of one sheet and no names.
fn read_set(set: &Value) -> Result<(Map<String, Value>, Vec<String>), String> {
    let layouts = set["layouts"].as_object().ok_or("the set has no layouts")?;
    let only = layouts.values().next().filter(|_| layouts.len() == 1);
    let sheets = only.and_then(|layout| layout["sheets"].as_array());
    let sheet = sheets
        .filter(|sheets| sheets.len() == 1)
        .map(|sheets| &sheets[0]);
    let plain = only.is_some_and(|layout| layout["names"].as_object().is_none_or(Map::is_empty));
    let cells = sheet
        .filter(|_| plain)
        .and_then(|sheet| sheet["cells"].as_object());
    let cells = cells.ok_or("only a set with one layout of one sheet and no names can be asked")?;
    let mut seen = BTreeSet::new();
    let formulas = set["cases"].as_array().into_iter().flatten();
    let formulas = formulas.filter_map(|case| case["formula"].as_str().map(str::to_owned));
    Ok((
        cells.clone(),
        formulas
            .filter(|formula| seen.insert(formula.clone()))
            .collect(),
    ))
}

/// The name of each function called in `formula`, upper case, text in quotes left out.
pub(crate) fn called(formula: &str) -> BTreeSet<String> {
    let (mut names, mut name, mut quoted) = (BTreeSet::new(), String::new(), false);
    for c in formula.chars() {
        if c == '"' {
            quoted = !quoted;
        }
        if quoted {
            name.clear();
        } else if c.is_ascii_alphanumeric() || c == '.' || c == '_' {
            name.push(c.to_ascii_uppercase());
        } else {
            if c == '(' && !name.is_empty() {
                names.insert(std::mem::take(&mut name));
            }
            name.clear();
        }
    }
    names
}

/// Whether `formula` can see how many sheets its workbook has or which one it is on.
pub(crate) fn sees_its_sheets(formula: &str) -> bool {
    called(formula)
        .iter()
        .any(|name| matches!(name.as_str(), "SHEET" | "SHEETS" | "CELL" | "ADDRESS" | "INFO"))
}

/// A witness-form cell as the Excel service takes it.
pub(crate) fn wire_cell(form: &str) -> Value {
    if form.starts_with('=') {
        json!({"type": "formula", "formula": form})
    } else if let Some(bits) = form.strip_prefix("0x") {
        json!({"type": "number", "bits": bits})
    } else if let Some(text) = form.strip_prefix("text:") {
        json!({"type": "text", "value": text, "mode": "cell"})
    } else if let Some(logical) = form.strip_prefix("logical:") {
        json!({"type": "boolean", "value": logical.eq_ignore_ascii_case("true"), "mode": "cell"})
    } else {
        let code = crate::cell_context::error_formula(form.trim_start_matches("error:"));
        json!({"type": "formula", "formula": code.unwrap_or("=#VALUE!")})
    }
}

/// One probe's answer as a cell-context answer.
pub(crate) fn probe_answer(probe: &ProbeAnswer) -> Value {
    let form = |answer: &Answer| match answer_to_encoded(answer, false) {
        Ok(form) if form == "empty" => "blank".to_owned(),
        Ok(form) => form,
        Err(RowOutcome::Unread { reason }) => format!("unread:{reason}"),
        Err(_) => "unread:no value".to_owned(),
    };
    match probe {
        ProbeAnswer::Refused(_) => json!({"value": "entry:refused", "spill": null}),
        ProbeAnswer::Value { value, spill } => {
            let spill = match spill {
                Some(Answer::Array { rows, cols, cells }) if rows * cols > 1 => {
                    let cells: Vec<String> = cells.iter().map(form).collect();
                    json!(cells.chunks(*cols).collect::<Vec<_>>())
                }
                // The service saw a spill and did not read it back (a case spill past its 64-row
                // bound, dc-c6431): Excel's answer is not measured, and null would say it did not spill.
                Some(Answer::Unread { reason }) => json!({ "unread": reason }),
                _ => Value::Null,
            };
            json!({"value": form(value), "spill": spill})
        }
    }
}

/// The formulas the cells of a sheet hold.
fn cell_formulas(cells: &Map<String, Value>) -> impl Iterator<Item = (&str, &str)> {
    cells
        .iter()
        .filter_map(|(at, form)| Some((at.as_str(), form.as_str()?)))
        .filter(|(_, form)| form.starts_with('='))
}

/// Why the sheet is not sent: a cell we refuse ourselves, or one whose text is longer than a cell
/// takes. Excel refuses the first for every question, the service takes each refusal for a crash,
/// and after three its workers stay down for an hour. Only REGEXREPLACE gives the second, and a
/// sheet with four of them stopped Excel at every question, five times (2026-12-17); another with
/// three was answered, and what made the difference is not known.
pub(crate) fn refused_sheet(cells: &Map<String, Value>) -> Option<String> {
    let answer = ours(cells, &["=1".to_owned()], &Value::Null).remove(0);
    let why = answer["value"].as_str().and_then(|form| form.strip_prefix("fault:"));
    if let Some(why) = why.filter(|why| why.contains("the entry was refused")) {
        return Some(why.to_owned());
    }
    if !cell_formulas(cells).any(|(_, formula)| called(formula).contains("REGEXREPLACE")) {
        return None;
    }
    let held: Vec<&str> = cell_formulas(cells).map(|(at, _)| at).collect();
    let long: Vec<String> = held.iter().map(|at| format!("=LEN({at})>32767")).collect();
    let answers = ours(cells, &long, &Value::Null);
    let at = answers.iter().position(|answer| answer["value"] == "logical:True")?;
    Some(format!("{} holds a text longer than a cell takes", held[at]))
}

/// Excel's NOW(), with the settings of the worker that gave it, as an answered set records them.
pub(crate) fn clock(client: &Client, wait: Duration) -> Result<Value, Failure> {
    let now = Question { cells: &Map::new(), formula: "=NOW()" };
    let reading = ask(client, &[now], wait).remove(0)?;
    let clock = reading.answer["value"].as_str().and_then(|form| form.strip_prefix("0x"));
    let clock = clock.ok_or_else(|| Failure::Unread("NOW() is not a number".to_owned()))?;
    Ok(provenance(&reading.environment, clock))
}

/// Why an answer given under `environment` does not belong in a set recorded with `settings`: the
/// Excel that gave it had another region or other separators. One worker can start while somebody
/// changes the region, and keep that when the others do not: that one named en-ZA and its separators
/// as the others did, and only Excel's own `international` list had the $ and the month first
/// (2026-12-23). A set kept before then has no such list.
pub(crate) fn other_settings(environment: &Value, settings: &Value) -> Option<Failure> {
    let (given, set) = (provenance(environment, ""), &settings["calculation_settings"]);
    let given = &given["calculation_settings"];
    let differs = |key: &&str| given[*key] != set[*key] && !(*key == "international" && set[*key].is_null());
    let keys = ["user_culture", "international_decimal_separator", "international_thousands_separator", "international"];
    let key = keys.iter().find(|key| differs(key))?;
    Some(Failure::Refused(format!("this Excel had other settings than the set's ({key})")))
}

/// The formulas that kept Excel busy past its deadline, one a line in `path`.
pub(crate) fn slow_formulas(path: &Path) -> BTreeSet<String> {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    text.lines().map(str::to_owned).collect()
}

/// Adds `formula` to the slow ones, so that nobody sends it again.
pub(crate) fn add_slow_formula(path: &Path, formula: &str) -> Result<(), String> {
    let mut slow = slow_formulas(path);
    slow.insert(formula.to_owned());
    let lines: Vec<&str> = slow.iter().map(String::as_str).collect();
    std::fs::write(path, lines.join("\n") + "\n").map_err(|e| format!("{}: {e}", path.display()))
}

pub(crate) fn case(cells: &Map<String, Value>, formula: &str) -> Value {
    json!({"sheets": [{"name": "D", "cells": cells}], "names": {}, "at": format!("D!{ANCHOR}"), "formula": formula})
}

/// The hash that ties an answer to its cells, its formula and the place of the formula.
pub(crate) fn book_sha(cells: &Map<String, Value>, formula: &str) -> String {
    let resolved = case(cells, formula).to_string();
    let mut ascii = String::with_capacity(resolved.len());
    for unit in resolved.encode_utf16() {
        match u8::try_from(unit) {
            Ok(byte) if byte.is_ascii() => ascii.push(char::from(byte)),
            _ => ascii.push_str(&format!("\\u{unit:04x}")),
        }
    }
    calc_verdict::sha256_hex(ascii.as_bytes())
}

/// The case as a kept set holds it: its id, its layout and its hash.
pub(crate) fn set_case(cells: &Map<String, Value>, formula: &str, id: &str, layout: &str) -> Value {
    let function = formula[1..]
        .split('(')
        .next()
        .filter(|_| formula.contains('('))
        .unwrap_or("?");
    let plain = function
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'.');
    json!({"id": id, "function": if plain { function } else { "?" }, "layout": layout,
        "at": format!("D!{ANCHOR}"), "formula": formula, "layout_sha": book_sha(cells, formula)})
}

/// `work(0)` to `work(count - 1)` on several threads that evaluate as deep as Excel does.
pub(crate) fn in_parallel<T: Send>(count: usize, work: impl Fn(usize) -> T + Sync) -> Vec<T> {
    let next = AtomicUsize::new(0);
    let threads = std::thread::available_parallelism()
        .map_or(4, usize::from)
        .clamp(1, 10);
    let mut done: Vec<(usize, T)> = Vec::with_capacity(count);
    std::thread::scope(|scope| {
        let workers: Vec<_> = (0..threads)
            .map(|_| {
                let thread = std::thread::Builder::new().stack_size(DEEP_STACK);
                let run = || {
                    calc_host::use_deep_stack_evaluation();
                    let numbers = std::iter::repeat_with(|| next.fetch_add(1, Ordering::Relaxed));
                    let mine = numbers.take_while(|i| *i < count).map(|i| (i, work(i)));
                    mine.collect::<Vec<_>>()
                };
                thread.spawn_scoped(scope, run).expect("a thread")
            })
            .collect();
        for worker in workers {
            done.extend(worker.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic)));
        }
    });
    done.sort_by_key(|(i, _)| *i);
    done.into_iter().map(|(_, answer)| answer).collect()
}

/// Our answer to every formula, on several threads. A panic is that formula's answer.
pub(crate) fn ours(cells: &Map<String, Value>, formulas: &[String], settings: &Value) -> Vec<Value> {
    let (locale, clock) = (recorded_locale(settings), recorded_clock(settings));
    let quiet = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let answers = in_parallel(formulas.len(), |i| {
        let answer = catch_unwind(AssertUnwindSafe(|| {
            let mut case = case(cells, &formulas[i]);
            case["excel_build"] = settings["capture_provenance"]["excel_build"].clone();
            evaluate(&case, locale, clock)
        }))
        .unwrap_or_else(|panic| {
            let text = panic.downcast_ref::<String>().cloned();
            let text = text.or_else(|| panic.downcast_ref::<&str>().map(|s| (*s).to_owned()));
            Err(format!("PANIC {}", text.unwrap_or_default()))
        });
        answer.unwrap_or_else(|why| json!({"value": format!("fault:{why}"), "spill": null}))
    });
    std::panic::set_hook(quiet);
    answers
}

/// A witness form for a reader: a number with its bits.
pub(crate) fn shown(answer: &Value) -> String {
    let one = |form: &str| match form
        .strip_prefix("0x")
        .and_then(|hex| u64::from_str_radix(hex, 16).ok())
    {
        Some(bits) => format!("{:?} [{bits:016x}]", f64::from_bits(bits)),
        None => form.to_owned(),
    };
    let value = one(answer["value"].as_str().unwrap_or("?"));
    if let Some(why) = answer["spill"]["unread"].as_str() {
        return format!("{value} spills, not read back ({why})");
    }
    let Some(rows) = answer["spill"].as_array() else {
        return value;
    };
    let row = |row: &Value| {
        let cells = row
            .as_array()
            .into_iter()
            .flatten()
            .map(|cell| one(cell.as_str().unwrap_or("?")));
        cells
            .map(|cell| cell.split(" [").next().unwrap_or_default().to_owned())
            .collect::<Vec<_>>()
            .join(" | ")
    };
    format!(
        "{value} spills {}",
        rows.iter().map(row).collect::<Vec<_>>().join(" ; ")
    )
}

fn clipped(text: &str) -> String {
    let mut out: String = text.chars().take(230).collect();
    if out.len() < text.len() {
        out.push('…');
    }
    out
}

/// Writes a set with one case a line, so that a change to it reads as one.
pub(crate) fn write_set(path: &Path, set: &Value) -> Result<(), String> {
    let mut head = set.as_object().cloned().unwrap_or_default();
    let cases = head.remove("cases").unwrap_or_default();
    let head = Value::from(head).to_string();
    let lines: Vec<String> = cases
        .as_array()
        .into_iter()
        .flatten()
        .map(Value::to_string)
        .collect();
    let text = format!(
        "{}, \"cases\": [\n{}\n]}}\n",
        &head[..head.len() - 1],
        lines.join(",\n")
    );
    let partial = path.with_extension("partial");
    std::fs::write(&partial, text)
        .and_then(|()| std::fs::rename(&partial, path))
        .map_err(|e| format!("{}: {e}", path.display()))
}

/// The separator Excel works with. `named` is Application's own, which counts only while it is told not to use the
/// system's; `listed` is what International gives for the one in force, with a space for a no-break space. On 25 December
/// 2026 the updated Excel named a comma for the thousands and listed the space, and the space is what its number formats
/// took: `=TEXT(1234.5,"0,,")` is `1235,,`.
pub(crate) fn separator_in_force(named: &str, listed: &Value) -> String {
    let plain = |text: &str| text.replace(['\u{a0}', '\u{202f}'], " ");
    match listed.as_str().filter(|listed| !listed.is_empty() && plain(listed) != plain(named)) {
        Some(listed) => listed.replace(' ', "\u{a0}"),
        None => named.to_owned(),
    }
}

/// Excel's settings as an answered set records them.
pub(crate) fn provenance(environment: &Value, clock: &str) -> Value {
    let text = |key: &str| environment[key].as_str().unwrap_or_default().to_owned();
    let separator = |key: &str, listed: &str| separator_in_force(&text(key), &environment["international"][listed]);
    json!({"calculation_settings": {
        "user_culture": text("user_culture"),
        "international_decimal_separator": separator("decimal_separator", "xlDecimalSeparator"),
        "international_thousands_separator": separator("thousands_separator", "xlThousandsSeparator"),
        "international": environment["international"],
        "calculation_clock": clock, "calculation_clock_after": clock}, "excel_build": text("file_version")})
}

/// Asks, and asks again every three minutes what the service puts off because of slow formulas.
fn ask_when_free(
    client: &Client,
    questions: &[Question],
) -> Vec<Result<crate::cell_service::Reading, Failure>> {
    let mut answers = ask(client, questions, QUEUE);
    loop {
        let put_off: Vec<usize> = (0..answers.len())
            .filter(|i| matches!(answers[*i], Err(Failure::Busy(_))))
            .collect();
        let Some(Err(why)) = put_off.first().map(|i| &answers[*i]) else {
            return answers;
        };
        println!("Trying again every 3 minutes: {why}");
        std::thread::sleep(Duration::from_secs(180));
        let again: Vec<Question> = put_off.iter().map(|i| questions[*i]).collect();
        for (i, answer) in put_off.into_iter().zip(ask(client, &again, QUEUE)) {
            answers[i] = answer;
        }
    }
}

pub fn run(args: &[String]) -> Result<(), String> {
    let options = parse(args)?;
    let ws = Workspace::load(&std::env::current_dir().map_err(|e| e.to_string())?)?;
    let read =
        |path: &Path| std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()));
    let json = |text: &str, path: &Path| {
        serde_json::from_str::<Value>(text).map_err(|e| format!("{}: {e}", path.display()))
    };
    let text = read(&options.batch)?;
    let (cells, formulas) = if options.batch.extension().is_some_and(|x| x == "json") {
        read_set(&json(&text, &options.batch)?)?
    } else {
        read_text(&text)?
    };
    if formulas.is_empty() {
        return Err("the batch has no formulas".to_owned());
    }
    let saved = options.batch.with_extension("answers.json");
    let mut set = if saved.exists() {
        json(&read(&saved)?, &saved)?
    } else {
        Value::Null
    };
    // Answers over other cells are of another question.
    if set["layouts"]["d"]["sheets"][0]["cells"] != Value::from(cells.clone()) {
        set = json!({"format": FORMAT, "family": "ask", "cases": [],
            "layouts": {"d": {"sheets": [{"name": "D", "cells": cells}], "names": {}}}});
    }
    let mut excel: BTreeMap<String, Value> = set["cases"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|case| Some((case["formula"].as_str()?.to_owned(), case["answer"].clone())))
        .collect();
    let mut unasked: BTreeMap<String, String> = BTreeMap::new();
    if options.excel {
        let slow_path = ws.root.join(CASES).join(SLOW);
        let slow = slow_formulas(&slow_path);
        let mut todo = Vec::new();
        for formula in formulas
            .iter()
            .filter(|formula| !excel.contains_key(*formula))
        {
            if slow.contains(formula) {
                unasked.insert(
                    formula.clone(),
                    "not sent: it keeps Excel busy past its deadline".to_owned(),
                );
            } else if called(formula)
                .iter()
                .any(|name| OUTSIDE.contains(&name.as_str()))
            {
                unasked.insert(
                    formula.clone(),
                    "not sent: it reads files, the web or other programs".to_owned(),
                );
            } else {
                todo.push(formula.clone());
            }
        }
        if !todo.is_empty() {
            if let Some(why) = refused_sheet(&cells) {
                return Err(format!("nothing asked: a cell of the sheet would stop Excel: {why}"));
            }
            let client = connect_client(None)?;
            let (total, mut asked, mut ended) = (todo.len(), 0, 0);
            for part in todo.chunks(TOGETHER) {
                let questions: Vec<Question> = part
                    .iter()
                    .map(|formula| Question { cells: &cells, formula })
                    .collect();
                let (mut stop, mut under) = (None, Vec::new());
                for (at, mut answer) in ask_when_free(&client, &questions).into_iter().enumerate() {
                    let formula = &part[at];
                    asked += 1;
                    if let Err(Failure::Deadline(_)) = answer {
                        answer = ask_when_free(&client, &questions[at..=at]).remove(0);
                    }
                    match answer {
                        Ok(reading) => {
                            under.push((formula, reading.environment));
                            excel.insert(formula.clone(), reading.answer);
                        }
                        Err(why) => {
                            if let Failure::Deadline(_) = why {
                                add_slow_formula(&slow_path, formula)?;
                            }
                            ended += usize::from(matches!(why, Failure::ExcelEnded(_)));
                            if why.of_the_service() || ended > 1 {
                                stop = Some(format!("{formula}: {why}"));
                            }
                            unasked.insert(formula.clone(), why.to_string());
                        }
                    }
                }
                if set["capture_provenance"].is_null()
                    && let Ok(settings) = clock(&client, QUEUE)
                {
                    set["capture_provenance"] = settings;
                }
                if !set["capture_provenance"].is_null() {
                    for (formula, environment) in under {
                        if let Some(why) = other_settings(&environment, &set["capture_provenance"]) {
                            excel.remove(formula);
                            unasked.insert(formula.clone(), why.to_string());
                        }
                    }
                }
                let cases = formulas.iter().enumerate().filter_map(|(i, formula)| {
                    let mut case = set_case(&cells, formula, &format!("{i:04}"), "d");
                    case["answer"] = excel.get(formula)?.clone();
                    Some(case)
                });
                set["cases"] = cases.collect();
                write_set(&saved, &set)?;
                if total > 500 {
                    println!("asked {asked} of {total}");
                }
                if let Some(why) = stop {
                    return Err(format!(
                        "{why}; the answers so far are in {}, run it again to go on",
                        saved.display()
                    ));
                }
            }
        }
    }
    if options.ours {
        report(&options, &cells, &formulas, &set, &excel, &unasked);
    } else {
        println!(
            "Excel answered {} of {}",
            formulas.len() - unasked.len(),
            formulas.len()
        );
        for (formula, why) in &unasked {
            println!("{formula} | {}", clipped(why));
        }
    }
    match &options.keep {
        Some(name) => keep(&ws.root, name, &cells, &formulas, &set, &excel),
        None => Ok(()),
    }
}

fn report(
    options: &Options,
    cells: &Map<String, Value>,
    formulas: &[String],
    set: &Value,
    excel: &BTreeMap<String, Value>,
    unasked: &BTreeMap<String, String>,
) {
    let mine = ours(cells, formulas, set);
    let (mut same, mut unmeasured, mut lines) = (0, 0, Vec::new());
    for (formula, mine) in formulas.iter().zip(&mine) {
        let theirs = excel.get(formula);
        if let Some(unread) = theirs.filter(|answer| spill_unread(answer)) {
            unmeasured += 1;
            lines.push(format!(
                "{formula} | {} | {} | not compared",
                clipped(&shown(unread)),
                clipped(&shown(mine))
            ));
            continue;
        }
        if theirs == Some(mine) {
            same += 1;
            if options.all {
                lines.push(format!("{formula} | {} | same", clipped(&shown(mine))));
            }
            continue;
        }
        let theirs = theirs.map_or_else(
            || {
                unasked
                    .get(formula)
                    .cloned()
                    .unwrap_or_else(|| "not asked".to_owned())
            },
            shown,
        );
        lines.push(format!(
            "{formula} | {} | {}",
            clipped(&theirs),
            clipped(&shown(mine))
        ));
    }
    println!(
        "same {same} differ {} not compared {unmeasured}   (formula | Excel | ours)",
        formulas.len() - same - unmeasured
    );
    for line in lines {
        println!("{line}");
    }
}

/// Keeps the batch in the cell-context family `functions`: the questions in this repository, the
/// same with Excel's answers in the evidence repository, in a file of their own so that two people
/// keeping batches never meet in one.
pub(crate) fn keep(
    root: &Path,
    name: &str,
    cells: &Map<String, Value>,
    formulas: &[String],
    set: &Value,
    excel: &BTreeMap<String, Value>,
) -> Result<(), String> {
    let (mut questions, mut answers, mut left) = (Vec::new(), Vec::new(), Vec::new());
    for (i, formula) in formulas.iter().enumerate() {
        let answer = excel.get(formula).filter(|answer| {
            let value = answer["value"].as_str().unwrap_or("unread:");
            value != "entry:refused" && !value.starts_with("unread:") && !spill_unread(answer)
        });
        let Some(answer) = answer else {
            left.push(formula);
            continue;
        };
        let mut case = set_case(cells, formula, &format!("{name} {i:04}"), name);
        questions.push(case.clone());
        case["answer"] = answer.clone();
        answers.push(case);
    }
    if questions.is_empty() {
        return Err("nothing kept: Excel answered none of these formulas".to_owned());
    }
    let layouts = json!({name: {"sheets": [{"name": "D", "cells": cells}], "names": {}}});
    let file = format!("functions-{name}.json");
    let evidence = crate::legacy::legacy_root(root)
        .path
        .join(crate::evidence::CHECKOUT)
        .join(ANSWERS);
    let (question_path, answer_path) = (root.join(CASES).join(&file), evidence.join(&file));
    if let Ok(text) = std::fs::read_to_string(&question_path) {
        let kept: Value = serde_json::from_str(&text).map_err(|e| format!("{file}: {e}"))?;
        if !holds(&kept, name, cells, formulas) {
            return Err(format!("{file} holds another batch: choose another name"));
        }
    }
    write_set(
        &question_path,
        &json!({"format": FORMAT, "family": "functions", "layouts": layouts, "cases": questions}),
    )?;
    write_set(
        &answer_path,
        &json!({"format": FORMAT, "family": "functions", "layouts": layouts, "cases": answers,
        "capture_provenance": set["capture_provenance"]}),
    )?;
    println!(
        "kept {} of {} in {file}, here and in the evidence repository",
        questions.len(),
        formulas.len()
    );
    for formula in left {
        println!("no worksheet answer, not kept: {formula}");
    }
    Ok(())
}

/// Whether a kept set is an earlier state of this batch: the same sheet, and no formula that the
/// batch no longer asks.
fn holds(kept: &Value, name: &str, cells: &Map<String, Value>, formulas: &[String]) -> bool {
    kept["layouts"][name]["sheets"][0]["cells"].as_object() == Some(cells)
        && kept["cases"].as_array().is_some_and(|cases| {
            cases.iter().all(|case| formulas.iter().any(|formula| case["formula"] == formula.as_str()))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_under_another_region_does_not_belong_in_the_set() {
        let under = |culture: &str, thousands: &str| {
            json!({"user_culture": culture, "decimal_separator": ".", "thousands_separator": thousands,
                "international": {"xlCurrencyCode": "R", "xlMDY": false}})
        };
        let set = provenance(&under("en-ZA", "\u{a0}"), "40e6a5623d71201e");
        assert_eq!(other_settings(&under("en-ZA", "\u{a0}"), &set), None);
        assert!(other_settings(&under("en-US", ","), &set).is_some());
        assert!(other_settings(&under("en-ZA", ","), &set).is_some());
        // What the service named for the worker of 23 December.
        let mut dollars = under("en-ZA", "\u{a0}");
        dollars["international"] = json!({"xlCurrencyCode": "$", "xlMDY": true});
        assert!(other_settings(&dollars, &set).is_some());
        // The separators in force are those Excel lists, whatever Application names.
        let mut stale = under("en-ZA", ",");
        stale["international"]["xlThousandsSeparator"] = json!(" ");
        assert_eq!(provenance(&stale, "")["calculation_settings"]["international_thousands_separator"], "\u{a0}");
        let mut old = set.clone();
        old["calculation_settings"].as_object_mut().unwrap().remove("international");
        assert_eq!(other_settings(&under("en-ZA", "\u{a0}"), &old), None);
    }

    #[test]
    fn a_kept_set_is_replaced_only_by_its_own_batch() {
        let (cells, formulas) = read_text("A1 = 2\n=A1\n=A1*3\n").unwrap();
        let kept = json!({"layouts": {"b": {"sheets": [{"name": "D", "cells": cells}]}},
            "cases": [{"formula": "=A1"}]});
        assert!(holds(&kept, "b", &cells, &formulas));
        assert!(!holds(&kept, "b", &cells, &["=A1*3".to_owned()]));
        let (other, _) = read_text("A1 = 3\n=A1\n").unwrap();
        assert!(!holds(&kept, "b", &other, &formulas));
    }

    #[test]
    fn a_batch_text_gives_cells_and_formulas() {
        let (cells, formulas) = read_text(
            "# a comment\nA1 = 3\nA2 = \"say \"\"x\"\"\"\nB10 = TRUE\nA4 = =1/0\n\n=A1 = 3\n=SUM(A1)\n=SUM(A1)\n",
        )
        .unwrap();
        assert_eq!(cells["A1"], "0x4008000000000000");
        assert_eq!(cells["A2"], "text:say \"x\"");
        assert_eq!(cells["B10"], "logical:true");
        assert_eq!(cells["A4"], "=1/0");
        assert_eq!(formulas, ["=A1 = 3", "=SUM(A1)"]);
        assert!(read_text("A1 : 3").is_err());
        assert!(read_text("A1 = 1\nA1048576 = 2\nXFD1 = 3\n=A1\n").is_err());
        assert!(read_text("A1 = 1\nJ1048576 = 2\n=A1\n").is_err());
        assert!(read_text("A1 = 1\nA1048576 = 2\n=A1\n").is_ok());
        assert!(read_text("A1 = three").is_err());
        assert!(read_text("AC1 = 1\n=A1\n").is_err());
    }

    #[test]
    fn a_sheet_with_a_cell_excel_does_not_take_is_found_before_asking() {
        let sheet = |text: &str| read_text(text).unwrap().0;
        let bad = sheet("A1 = 1\nM2 = =ROUND(1.7976931348623157E+308,-308)\n=A1");
        assert!(refused_sheet(&bad).is_some_and(|why| why.contains("1.7976931348623157E+308")));
        assert_eq!(refused_sheet(&sheet("A1 = =1/0\nA2 = \"a\"\n=A1")), None);
        let long = |count: u32| {
            sheet(&format!("A1 = 1\nB2 = =REGEXREPLACE(REPT(\"a\",{count}),\"a\",\"bb\")\n=A1"))
        };
        assert!(refused_sheet(&long(16384)).is_some_and(|why| why.starts_with("B2 ")));
        assert_eq!(refused_sheet(&long(16383)), None);
    }

    #[test]
    fn formulas_that_see_their_sheet_or_the_world_are_found() {
        assert!(sees_its_sheets("=1+sheet()") && sees_its_sheets("=CELL(\"row\",A1)"));
        assert!(!sees_its_sheets("=SUM(D!A1)") && !sees_its_sheets("=LEN(\"SHEET(\")"));
        assert!(called("=IF(1,rtd(\"a\"))").contains("RTD"));
        assert!(!called("=LEN(\"RTD(1)\")").contains("RTD"));
    }

    #[test]
    fn our_answers_come_in_the_order_of_the_formulas() {
        let (cells, formulas) =
            read_text("A1 = 2\n=A1*3\n=TRANSPOSE({1;2})\n=1/0\n=ROW(7)\n").unwrap();
        let answers = ours(&cells, &formulas, &Value::Null);
        assert_eq!(answers[0]["value"], "0x4018000000000000");
        assert_eq!(
            answers[1]["spill"],
            json!([["0x3ff0000000000000", "0x4000000000000000"]])
        );
        assert_eq!(answers[2]["value"], "error:Div0");
        assert_eq!(answers[3]["value"], "entry:refused");
        assert!(shown(&answers[0]).starts_with("6.0 [4018"));
    }

    #[test]
    fn a_spill_the_service_did_not_read_is_unmeasured_never_no_spill() {
        // dc-c6431 item 4: =FACT(SEQUENCE(148,1,23)) spills 148 rows in Excel, past the service's bound.
        let probe = ProbeAnswer::Value {
            value: Answer::Number(0x4024_0000_0000_0000),
            spill: Some(Answer::Unread {
                reason: "spill-larger-than-the-bound".into(),
            }),
        };
        let answer = probe_answer(&probe);
        assert_eq!(answer["spill"], json!({"unread": "spill-larger-than-the-bound"}));
        assert!(spill_unread(&answer));
        assert!(shown(&answer).contains("not read back"));
        let plain = probe_answer(&ProbeAnswer::Value {
            value: Answer::Number(0x4024_0000_0000_0000),
            spill: None,
        });
        assert_eq!(plain["spill"], Value::Null);
        assert!(!spill_unread(&plain));
    }

    #[test]
    fn a_deep_recursion_gets_excels_answer_not_the_shallow_refusal() {
        // money-r9-rec2 (Excel 16.0.20625): 4000 levels answer 4000, 5000 pass the recursion budget.
        let rec = "=LET(f,LAMBDA(g,n,IF(n<=0,0,1+g(g,n-1))),";
        let (cells, formulas) = read_text(&format!("{rec}f(f,4000))\n{rec}f(f,5000))\n")).unwrap();
        let answers = ours(&cells, &formulas, &Value::Null);
        assert_eq!(answers[0]["value"], format!("0x{:016x}", 4000f64.to_bits()));
        assert_eq!(answers[1]["value"], "error:Num");
        let case = case(&cells, &formulas[0]);
        let judged = crate::cell_context::on_a_deep_stack(|| evaluate(&case, None, None));
        assert_eq!(judged.unwrap()["value"], answers[0]["value"]);
    }

    #[test]
    fn a_kept_case_hashes_as_the_sets_already_kept() {
        // functions-*.json hold hashes of Python's canonical JSON: sorted keys, no blanks, ASCII.
        let cells = Map::from_iter([("A1".to_owned(), Value::from("text:é"))]);
        let expected = calc_verdict::sha256_hex(
            r#"{"at":"D!AC1","formula":"=A1","names":{},"sheets":[{"cells":{"A1":"text:\u00e9"},"name":"D"}]}"#.as_bytes(),
        );
        assert_eq!(set_case(&cells, "=A1", "0000", "d")["layout_sha"], expected);
    }
}
