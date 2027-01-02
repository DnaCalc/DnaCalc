//! Excel for Mac in the place of the shared service (`run --excel-for-mac`): a workbook for each sheet of questions,
//! which Excel on this Mac opens, calculates and saves.
//!
//! Its answers are its own: Excel for Windows is the reference. They stay in a folder with the file [`MARK`], which
//! `keep` refuses, and last bits are counted and not followed up, because Excel for Mac rounds otherwise
//! (`tools/mac-batch/README.md`).
//!
//! Excel must not run when a run starts. What runs then belongs to the run: a question that takes too long ends it.

use super::case::Case;
use super::excel::{Excel, Misses, ours_alone, sheet};
use crate::cell_ask::ANCHOR;
use crate::cell_context::{a1, lay_out, witness_form};
use crate::cell_service::{Failure, PROBES, Reading};
use calc_host::value::CellKey;
use calc_host::{HostOptions, HostSession, MemorySource, OpenPolicy, ProjectedValue, ProjectionRequest, project};
use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The file that marks a folder with answers of Excel for Mac.
pub const MARK: &str = "EXCEL-FOR-MAC";

/// How long Excel may take to start, and to open, calculate and save a sheet.
const START: Duration = Duration::from_secs(90);
const DEADLINE: Duration = Duration::from_secs(30);

const ABOUT: &str = "About";
/// What each workbook asks of the Excel that answers it, in B1 and below. FIXED and a fraction show the separators.
const ASKED: [&str; 7] =
    ["=NOW()", "=INFO(\"system\")", "=INFO(\"release\")", "=INFO(\"osversion\")", "=MID(1/2,2,1)", "=MID(FIXED(1234,0),2,1)", A_DATE];
/// A date that says in which order the day, the month and the year stand. System Settings can set it apart from the region.
const A_DATE: &str = "=DATEVALUE(\"1/2/3\")";

/// Waits until the workbook is open, and calculates, saves and closes it. `open` has opened it, because that gives
/// Excel leave to read and write the file, which a script alone would have to ask the person for.
const SCRIPT: &str = "on run argv
set wanted to item 1 of argv
with timeout of 600 seconds
tell application \"Microsoft Excel\"
repeat until (name of every workbook) contains wanted
delay 0.1
end repeat
set book to workbook wanted
calculate full
save book
close book saving no
end tell
end timeout
end run";

/// Ends Excel, unless a workbook that is not the run's is open in it.
const QUIT: &str = "tell application \"Microsoft Excel\"
if (count of workbooks) is 0 then quit saving no
end tell";

/// What calculates a workbook in its place.
pub trait Calculates {
    fn calculate(&mut self, book: &Path) -> Result<(), Failure>;
}

/// The Excel of this Mac.
pub struct Program {
    /// Whether this run has started it.
    started: bool,
}

/// Runs a program to its end, or ends it after `most`: `None`.
fn within(command: &mut Command, most: Duration) -> Result<Option<(bool, String)>, String> {
    let mut child = command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped()).spawn().map_err(|e| e.to_string())?;
    let started = Instant::now();
    while started.elapsed() < most {
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            let mut text = String::new();
            if let Some(mut errors) = child.stderr.take() {
                let _ = std::io::Read::read_to_string(&mut errors, &mut text);
            }
            return Ok(Some((status.success(), text.trim().to_owned())));
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let _ = child.kill();
    let _ = child.wait();
    Ok(None)
}

fn runs() -> Result<bool, String> {
    let (found, why) = within(Command::new("/usr/bin/pgrep").args(["-x", "Microsoft Excel"]), DEADLINE)?.ok_or("pgrep does not end")?;
    if why.is_empty() { Ok(found) } else { Err(format!("pgrep: {why}")) }
}

impl Program {
    pub fn new() -> Result<Self, String> {
        if runs()? {
            return Err("Excel is open: quit it first. A run has Excel to itself, and ends it when a question takes too long".to_owned());
        }
        Ok(Self { started: false })
    }

    fn end(&mut self) {
        let _ = within(Command::new("/usr/bin/pkill").args(["-9", "-x", "Microsoft Excel"]), DEADLINE);
        self.started = false;
        let since = Instant::now();
        while since.elapsed() < DEADLINE && runs() == Ok(true) {
            std::thread::sleep(Duration::from_millis(200));
        }
    }
}

impl Calculates for Program {
    fn calculate(&mut self, book: &Path) -> Result<(), Failure> {
        let gone = Failure::NoConnection;
        let most = if self.started { DEADLINE } else { START };
        self.started = true;
        // Without `-g` each workbook would take the keyboard from the person at the Mac.
        let opened = within(Command::new("/usr/bin/open").args(["-g", "-a", "Microsoft Excel"]).arg(book), most).map_err(gone)?;
        match opened {
            Some((true, _)) => {}
            Some((false, why)) => return Err(gone(why)),
            None => return Err(gone("Excel does not start".to_owned())),
        }
        let name = book.file_name().unwrap_or_default();
        match within(Command::new("/usr/bin/osascript").args(["-e", SCRIPT]).arg(name), most).map_err(gone)? {
            Some((true, _)) => Ok(()),
            Some((false, _)) if runs() == Ok(false) => {
                self.started = false;
                Err(Failure::ExcelEnded("Excel ended".to_owned()))
            }
            Some((false, why)) => Err(gone(format!("Excel does not do what the script asks: {why}"))),
            None => {
                self.end();
                Err(Failure::Deadline(format!("no answer within {} s", most.as_secs())))
            }
        }
    }
}

impl Drop for Program {
    fn drop(&mut self) {
        if self.started && runs() == Ok(true) {
            let _ = within(Command::new("/usr/bin/osascript").args(["-e", QUIT]), DEADLINE);
        }
    }
}

pub struct ForMac<C> {
    excel: C,
    folder: PathBuf,
    settings: Value,
    /// The formulas that are known to keep Excel busy or to end it, each with its cells.
    hangs: Vec<(Map<String, Value>, String)>,
    books: usize,
    spent: f64,
    misses: Misses,
}

/// The cases of `crates/calc-func/excel-hangs.json` that say their formula.
pub fn hangs(root: &Path) -> Result<Vec<(Map<String, Value>, String)>, String> {
    let path = root.join(crate::excel_hangs::PATH);
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let list: Value = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    let cases = list["cases"].as_array().into_iter().flatten();
    Ok(cases.filter_map(|case| Some((case["cells"].as_object().cloned().unwrap_or_default(), case["formula"].as_str()?.to_owned()))).collect())
}

/// Makes `folder` one for answers of Excel for Mac, unless it holds others.
pub fn mark(folder: &Path) -> Result<(), String> {
    let mark = folder.join(MARK);
    if !mark.exists() && folder.join("visits.jsonl").exists() {
        return Err(format!("{} holds answers of another Excel: give --folder", folder.display()));
    }
    std::fs::write(&mark, "The answers in this folder are those of Excel for Mac. They never stand among the recorded answers.\n")
        .map_err(|e| format!("{}: {e}", mark.display()))
}

/// Refuses a folder with answers of Excel for Mac for anything that takes them for those of Excel for Windows.
pub fn refuse_marked(folder: &Path) -> Result<(), String> {
    if folder.join(MARK).exists() {
        return Err(format!("{} holds answers of Excel for Mac, which are no reference", folder.display()));
    }
    Ok(())
}

/// The output of a small program of the system, without its line end.
fn told(program: &str, args: &[&str]) -> String {
    let out = Command::new(program).args(args).output();
    out.map(|out| String::from_utf8_lossy(&out.stdout).trim().to_owned()).unwrap_or_default()
}

/// The Mac's region as a language tag: `en-US`.
pub fn region() -> String {
    let named = told("/usr/bin/defaults", &["read", "-g", "AppleLocale"]);
    named.split('@').next().unwrap_or_default().replace('_', "-")
}

/// What stands in the cells of a saved workbook, not calculated here, and where an answer has spilled.
struct Saved(HostSession);

impl Saved {
    fn open(bytes: Vec<u8>) -> Result<Self, String> {
        let session = HostSession::open(Arc::new(MemorySource::new(bytes)), &OpenPolicy::default(), HostOptions::default());
        session.map(Self).map_err(|e| format!("open: {e}"))
    }

    fn key(&self, sheet: &str, at: &str) -> Result<CellKey, String> {
        let sheets = self.0.host().sheets();
        let id = sheets.iter().find(|s| s.name().text().to_string_lossy() == sheet).ok_or_else(|| format!("no sheet {sheet}"))?.id();
        let (row, column) = a1(at).ok_or_else(|| format!("{at}: not a cell"))?;
        CellKey::new(id, row, column).map_err(|e| format!("{at}: {e:?}"))
    }

    fn values(&self, cells: Vec<CellKey>) -> Result<Vec<Option<String>>, String> {
        let page = project(self.0.host(), &ProjectionRequest { cells }).map_err(|e| format!("project: {e:?}"))?;
        let form = |value: &ProjectedValue| match value {
            ProjectedValue::FileCached(cache) => Some(witness_form(&cache.value().to_value())),
            ProjectedValue::Literal(value) => Some(witness_form(value)),
            // What follows the clock no longer stands once the file is open.
            ProjectedValue::Stale(stale) => stale.file_cache().map(|cache| witness_form(&cache.value().to_value())),
            ProjectedValue::Empty => Some("blank".to_owned()),
            _ => None,
        };
        Ok(page.cells().iter().map(|cell| form(cell.value())).collect())
    }

    fn answer(&self, sheet: &str, at: &str) -> Result<Value, String> {
        let at = self.key(sheet, at)?;
        let value = self.values(vec![at])?.remove(0).ok_or("Excel has not calculated it")?;
        let area = self.0.host().spill_area(at).filter(|area| area.first() != area.last());
        let Some(area) = area else { return Ok(json!({"value": value, "spill": null})) };
        let (first, last) = (area.first(), area.last());
        let rows = (first.row()..=last.row()).map(|row| {
            let keys = (first.column()..=last.column()).map(|column| CellKey::new(at.sheet(), row, column).map_err(|e| format!("{e:?}")));
            let values = self.values(keys.collect::<Result<_, _>>()?)?;
            values.into_iter().collect::<Option<Vec<_>>>().ok_or_else(|| "a spill was not read back".to_owned())
        });
        Ok(json!({"value": value, "spill": rows.collect::<Result<Vec<_>, String>>()?}))
    }
}

/// Refuses a region whose dates have another order than Excel's, which answered [`A_DATE`] with `excel`.
fn same_dates(settings: &Value, excel: &str) -> Result<(), String> {
    let ours = ours_alone(&Map::new(), A_DATE, settings);
    if ours["value"] == excel {
        return Ok(());
    }
    let culture = settings["calculation_settings"]["user_culture"].as_str().unwrap_or_default();
    Err(format!("{}: {excel} in Excel, {} in {culture}. Name a region with this Mac's order of dates: --culture en-ZA has the year first", &A_DATE[1..], ours["value"]))
}

type Answers = Vec<Result<Value, String>>;

impl<C: Calculates> ForMac<C> {
    /// Asks Excel what it is and its clock.
    pub fn new(excel: C, folder: PathBuf, culture: &str, hangs: Vec<(Map<String, Value>, String)>, misses: Misses) -> Result<Self, String> {
        if calc_host::FormatProfile::for_culture(culture).is_none() {
            return Err(format!("{culture}: DNA Calc does not know this region; see --culture"));
        }
        let mut this = Self { excel, folder, settings: Value::Null, hangs, books: 0, spent: 0.0, misses };
        let (_, about) = this.ask("D", &Map::new(), &[(ANCHOR.to_owned(), "=1".to_owned())]).map_err(|why| why.to_string())?;
        let text = |i: usize| about[i].strip_prefix("text:").unwrap_or_default();
        let clock = about[0].strip_prefix("0x").ok_or("NOW() is not a number")?;
        if text(1) != "mac" {
            return Err(format!("INFO(\"system\") is {}, not mac", text(1)));
        }
        this.settings = json!({
            "calculation_settings": {"user_culture": culture, "international_decimal_separator": text(4),
                "international_thousands_separator": text(5), "calculation_clock": clock, "calculation_clock_after": clock},
            "excel_build": format!("Excel for Mac {}", text(2)), "system": text(3),
            "mac_processor": told("/usr/sbin/sysctl", &["-n", "machdep.cpu.brand_string"])});
        same_dates(&this.settings, &about[6])?;
        Ok(this)
    }

    /// Excel's answers to `formulas` on the sheet `on`, which read `cells` of the sheet D, and what it says of itself.
    fn ask(&mut self, on: &str, cells: &Map<String, Value>, formulas: &[(String, String)]) -> Result<(Answers, Vec<String>), Failure> {
        let unread = Failure::Unread;
        let mut sheets = vec![json!({"name": "D", "cells": cells})];
        if on != "D" {
            sheets.push(json!({"name": on, "cells": {}}));
        }
        sheets.push(json!({"name": ABOUT, "cells": {}}));
        let mut laid = lay_out(&json!({"sheets": sheets, "names": {}}), None, None).map_err(unread)?;
        let entries: Vec<_> = formulas.iter().map(|(at, formula)| (format!("{on}!{at}"), formula.clone())).collect();
        let entered = laid.enter_dynamic(&entries).map_err(unread)?;
        let about: Vec<_> = (1..).zip(ASKED).map(|(row, formula)| (format!("{ABOUT}!B{row}"), formula.to_owned())).collect();
        laid.enter_all(&about).map_err(unread)?;
        let mut bytes = Vec::new();
        laid.save_uncalculated(&mut bytes).map_err(unread)?;

        // Each has a name of its own: Excel opens no second workbook of one name.
        self.books += 1;
        let path = self.folder.join(format!("question-{}-{}.xlsx", std::process::id(), self.books));
        let disk = |e: std::io::Error| Failure::NoConnection(format!("{}: {e}", path.display()));
        std::fs::write(&path, bytes).map_err(disk)?;
        let started = Instant::now();
        let done = self.excel.calculate(&path);
        self.spent += started.elapsed().as_secs_f64();
        let saved = done.and_then(|()| std::fs::read(&path).map_err(disk));
        let _ = std::fs::remove_file(&path);

        let saved = Saved::open(saved?).map_err(unread)?;
        let keys = (1..=ASKED.len()).map(|row| saved.key(ABOUT, &format!("B{row}"))).collect::<Result<_, _>>().map_err(unread)?;
        let about = saved.values(keys).map_err(unread)?.into_iter().collect::<Option<Vec<_>>>();
        let about = about.ok_or_else(|| Failure::Unread("Excel has not calculated the workbook".to_owned()))?;
        // An Excel that reads a number of the file as its neighbour answers another question.
        let given: Vec<_> = cells.iter().filter_map(|(at, form)| Some((at, form.as_str().filter(|form| !form.starts_with(['=', 'e']))?))).collect();
        let keys = given.iter().map(|(at, _)| saved.key("D", at)).collect::<Result<_, _>>().map_err(unread)?;
        let read = saved.values(keys).map_err(unread)?;
        let other: Vec<(u32, String)> = given.iter().zip(read).filter_map(|((at, form), read)| {
            let read = read.unwrap_or_default();
            (!read.eq_ignore_ascii_case(form)).then(|| (a1(at).map_or(0, |at| at.0), format!("Excel has {read} in {at}, not {form}")))
        }).collect();
        let row = |at: &str| a1(at).map_or(0, |at| at.0);
        let answers = formulas.iter().enumerate().map(|(i, (at, _))| {
            if !entered[i] {
                return Err("the formula cannot be entered".to_owned());
            }
            // On a sheet of many, the cells of a question stand from its row on to that of the next.
            let next = formulas.get(i + 1).map_or(u32::MAX, |(at, _)| row(at));
            let mine = |at: u32| formulas.len() == 1 || (row(formulas[i].0.as_str())..next).contains(&at);
            match other.iter().find(|(at, _)| mine(*at)) {
                Some((_, why)) => Err(why.clone()),
                None => saved.answer(on, at),
            }
        });
        Ok((answers.collect(), about))
    }

    fn failed(&self, function: &str, why: Failure) -> Failure {
        if matches!(why, Failure::Deadline(_) | Failure::ExcelEnded(_)) {
            self.misses.add(function);
        }
        why
    }

    fn known_to_hang(&self, cells: &Map<String, Value>, formula: &str) -> bool {
        self.hangs.iter().any(|(of, hang)| hang == formula && of == cells)
    }
}

impl<C: Calculates> Excel for ForMac<C> {
    fn sheet(&mut self, cases: &[Case]) -> Result<Answers, Failure> {
        let hangs = |case: &Case| case.alone().is_ok_and(|(cells, formula)| self.known_to_hang(&cells, &formula));
        if cases.iter().any(hangs) {
            return Err(Failure::Refused("a formula of excel-hangs.json".to_owned()));
        }
        let (cells, formulas) = sheet(cases);
        let (mut answers, _) = self.ask(PROBES, &cells, &formulas).map_err(|why| self.failed(cases.first().map_or("", |case| &case.function), why))?;
        answers.truncate(cases.len());
        Ok(answers)
    }

    fn alone(&mut self, cells: &Map<String, Value>, formula: &str) -> Result<Reading, Failure> {
        if self.known_to_hang(cells, formula) {
            return Err(Failure::Refused("a formula of excel-hangs.json".to_owned()));
        }
        let function = formula.trim_start_matches('=').split_once('(').map_or("", |(name, _)| name);
        let asked = self.ask("D", cells, &[(ANCHOR.to_owned(), formula.to_owned())]);
        let (mut answers, _) = asked.map_err(|why| self.failed(function, why))?;
        Ok(Reading {
            answer: answers.remove(0).map_err(Failure::Unread)?,
            book: String::new(),
            marked: true,
            excel_build: self.settings["excel_build"].as_str().unwrap_or_default().to_owned(),
            worker: "Excel for Mac".to_owned(),
            threading: String::new(),
            answered_at: crate::accept::utc_now(),
            environment: Value::Null,
        })
    }

    fn quick(&mut self) -> bool {
        self.alone(&Map::new(), "=1").is_ok()
    }

    fn misses(&self, function: Option<&str>) -> usize {
        self.misses.last_hour(function)
    }

    fn settings(&self) -> &Value {
        &self.settings
    }

    fn spent(&self) -> f64 {
        self.spent
    }

    fn rounds_as_ours(&self) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fuzz::rng::hex_f64;
    use calc_host::{SavePolicy, SkinIntent};

    /// An Excel that leaves the workbook as it was.
    struct Idle;

    impl Calculates for Idle {
        fn calculate(&mut self, _: &Path) -> Result<(), Failure> {
            Ok(())
        }
    }

    /// Our own engine, which opens, calculates and saves as Excel does.
    struct Ours;

    impl Calculates for Ours {
        fn calculate(&mut self, book: &Path) -> Result<(), Failure> {
            let bytes = std::fs::read(book).unwrap();
            let options = HostOptions { locale: calc_host::FormatProfile::for_culture("en-US"), ..HostOptions::default() };
            let mut session = HostSession::open(Arc::new(MemorySource::new(bytes)), &OpenPolicy::default(), options).unwrap();
            session.set_clock(Some(46_378.25));
            assert!(session.dispatch(SkinIntent::Recalculate).error.is_none());
            let mut bytes = Vec::new();
            session.save(&SavePolicy::default(), &mut bytes).unwrap();
            std::fs::write(book, bytes).unwrap();
            Ok(())
        }
    }

    fn folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("mac-fuzz-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    /// The Excel without the question of what it is, which our engine answers as Excel for Windows.
    fn excel<C: Calculates>(excel: C, folder: PathBuf) -> ForMac<C> {
        let hang = (Map::new(), "=SQRT(2)".to_owned());
        ForMac { excel, misses: Misses(folder.join("misses.txt")), folder, settings: super::super::excel::usual_settings(), hangs: vec![hang], books: 0, spent: 0.0 }
    }

    fn case(function: &str, args: Vec<Value>) -> Case {
        Case { function: function.to_owned(), args, typed: 0, edge: false }
    }

    #[test]
    fn a_saved_workbook_gives_the_answers_of_its_cases_and_their_spills() {
        let folder = folder("answers");
        let mut excel = excel(Ours, folder.clone());
        let column = json!({"range": [[hex_f64(3.0)], [null], [hex_f64(0.1 + 0.2)], ["a"], [true]]});
        let cases = [
            case("SUM", vec![column.clone(), hex_f64(1.0)]),
            case("SORT", vec![column]),
            case("SQRT", vec![hex_f64(-1.0)]),
            case("LEFT", vec![json!("text"), hex_f64(2.0)]),
        ];
        let answers: Vec<Value> = excel.sheet(&cases).unwrap().into_iter().map(Result::unwrap).collect();
        assert_eq!(answers[0], json!({"value": hex_f64(4.3), "spill": null}));
        assert_eq!(answers[1]["spill"].as_array().map(Vec::len), Some(5), "{}", answers[1]);
        assert_eq!(answers[2]["value"], "error:Num");
        assert_eq!(answers[3]["value"], "text:te");
        for (case, answer) in cases.iter().zip(&answers) {
            let (cells, formula) = case.alone().unwrap();
            assert_eq!(excel.alone(&cells, &formula).unwrap().answer, *answer, "{formula}");
        }
        assert!(matches!(excel.alone(&Map::new(), "=SQRT(2)"), Err(Failure::Refused(_))));
        let idle = super::tests::excel(Idle, folder.clone()).alone(&Map::new(), "=1");
        assert!(matches!(idle, Err(Failure::Unread(_))), "{idle:?}");
        assert!(std::fs::read_dir(&folder).unwrap().next().is_none(), "no workbook is left behind");
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_region_with_another_order_of_dates_is_refused() {
        let settings = |culture: &str| {
            let mut settings = super::super::excel::usual_settings();
            settings["calculation_settings"]["user_culture"] = culture.into();
            settings
        };
        // 2 January 2003, and 3 February 2001 where System Settings put the year first.
        let (month_first, year_first) = (hex_f64(37_623.0), hex_f64(36_925.0));
        for (culture, same, other) in [("en-US", &month_first, &year_first), ("en-ZA", &year_first, &month_first)] {
            assert_eq!(same_dates(&settings(culture), same.as_str().unwrap()), Ok(()));
            assert!(same_dates(&settings(culture), other.as_str().unwrap()).is_err());
        }
    }

    #[test]
    fn a_folder_has_the_answers_of_one_excel_only() {
        let folder = folder("mark");
        assert!(refuse_marked(&folder).is_ok());
        mark(&folder).unwrap();
        std::fs::write(folder.join("visits.jsonl"), "").unwrap();
        assert!(mark(&folder).is_ok() && refuse_marked(&folder).is_err());
        std::fs::remove_file(folder.join(MARK)).unwrap();
        assert!(mark(&folder).is_err());
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
