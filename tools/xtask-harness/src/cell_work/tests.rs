//! The steps against a pretend Excel service, through the client the program runs, and a pretend clone.
use super::*;
use crate::cell_service::pretend::{Does, Service, service};
use std::collections::VecDeque;

/// Excel's rule in these tests is twice the number in the formula.
fn excel(formula: &str) -> f64 {
    2.0 * formula[1..].parse::<f64>().unwrap()
}

fn form(value: f64) -> Value {
    json!({"value": format!("0x{:016x}", value.to_bits()), "spill": null})
}

/// A clone whose build answers with `rule(formula, repairs)`.
struct Pretend {
    rule: fn(&str, usize) -> f64,
    results: VecDeque<Option<Result_>>,
    checks: VecDeque<bool>,
    did: Vec<String>,
    requests: Vec<Value>,
    saved: String,
    slow: PathBuf,
}

impl Pretend {
    fn new(name: &str, rule: fn(&str, usize) -> f64) -> Pretend {
        let slow = std::env::temp_dir().join(format!("cell-work-{}-{name}.txt", std::process::id()));
        let _ = std::fs::remove_file(&slow);
        Pretend {
            rule,
            results: VecDeque::new(),
            checks: VecDeque::new(),
            did: Vec::new(),
            requests: Vec::new(),
            saved: String::new(),
            slow,
        }
    }

    fn repairs(mut self, count: usize) -> Pretend {
        for n in 1..=count {
            let commit = Result_::Commit { commit: format!("c{n}"), notes: "a rule".to_owned(), reaches: Vec::new() };
            self.results.push_back(Some(commit));
        }
        self
    }
}

impl Bench for Pretend {
    fn save(&mut self, work: &Work) -> Result<(), String> {
        self.saved = serde_json::to_string_pretty(work).unwrap();
        Ok(())
    }
    fn slow_path(&self) -> PathBuf {
        self.slow.clone()
    }
    fn record(&mut self, batch: &Batch) -> Result<(), String> {
        self.did.push(format!("record {}", batch.name));
        Ok(())
    }
    fn ours(&mut self, work: &Work) -> Result<Vec<Vec<Value>>, String> {
        self.did.push("ours".to_owned());
        let answer = |item: &Item| form((self.rule)(&item.formula, work.repairs.len()));
        Ok(work.batches.iter().map(|b| b.questions.iter().map(answer).collect()).collect())
    }
    fn baseline(&mut self) -> Result<String, String> {
        self.did.push("baseline".to_owned());
        Ok("base".to_owned())
    }
    fn repair(&mut self, _: usize, request: &Value) -> Result<Option<Result_>, String> {
        self.did.push("repair".to_owned());
        self.requests.push(request.clone());
        Ok(self.results.pop_front().flatten())
    }
    fn has_result(&self, _: usize) -> bool {
        !self.results.is_empty()
    }
    fn accept(&mut self, _: &Work, _: &str) -> Result<(), String> {
        Ok(())
    }
    fn test(&mut self, _: &Work) -> Result<(Vec<Check>, String), String> {
        self.did.push("test".to_owned());
        let passed = self.checks.pop_front().unwrap_or(true);
        let check = Check { name: "check".to_owned(), passed, detail: json!("row 7") };
        Ok((vec![check], "tested".to_owned()))
    }
    fn land(&mut self, _: &Work) -> Result<Value, String> {
        self.did.push("land".to_owned());
        Ok(json!({"commit": "landed"}))
    }
}

fn function(evidence: &str, fresh: &[&str]) -> Work {
    let mut work = Work::new("FACT", "dc-test");
    work.add("e".to_owned(), Use::Evidence, evidence).unwrap();
    for (n, text) in fresh.iter().enumerate() {
        work.add(format!("f{n}"), Use::Closed, text).unwrap();
    }
    work
}

fn go(work: &mut Work, service: &Service, bench: &mut Pretend) -> End {
    go_with(work, service, bench, Duration::from_secs(20))
}

fn go_with(work: &mut Work, service: &Service, bench: &mut Pretend, answer: Duration) -> End {
    let patience = Patience { answer, pause: Duration::ZERO, rounds: 3 };
    let end = work_on(work, &service.client, &patience, bench).unwrap_err();
    bench.save(work).unwrap();
    end
}

fn asked(service: &Service) -> Vec<String> {
    service.asked.lock().unwrap().clone()
}

/// Wrong until the first repair, then Excel's rule.
fn repaired_once(formula: &str, repairs: usize) -> f64 {
    if repairs == 0 { 0.0 } else { excel(formula) }
}

#[test]
fn an_answer_of_an_excel_under_another_region_is_asked_again() {
    let service = service(vec![Does::Number(1.0), Does::OtherRegion(7.0)], excel);
    let mut bench = Pretend::new("region", |formula, _| excel(formula));
    let mut work = function("=1\n=2\n", &[]);
    go(&mut work, &service, &mut bench);
    assert_eq!(asked(&service), ["=1", "=2", "=2"]);
    let Asked::Answered(reading) = &work.batches[0].questions[1].asked else { panic!("no answer") };
    assert_eq!(reading.answer["value"], "0x4010000000000000");
}

#[test]
fn a_function_goes_from_questions_to_a_landed_repair_by_itself() {
    let service = service(Vec::new(), excel);
    let mut bench = Pretend::new("lands", repaired_once).repairs(1);
    let mut work = function("=1\n=2\n", &["=3\n"]);
    assert_eq!(go(&mut work, &service, &mut bench), End::Landed);
    assert_eq!(
        bench.did,
        ["record e", "ours", "baseline", "repair", "ours", "record e", "record f0", "ours", "test", "land"]
    );
    // The fresh question was asked after the repair, and the repairer never saw it.
    assert_eq!(asked(&service), ["=1", "=2", "=3"]);
    let request = bench.requests[0].to_string();
    assert!(request.contains("\"=2\"") && !request.contains("\"=3\""), "{request}");
}

#[test]
fn an_unanswered_question_is_asked_again_and_never_compared_before() {
    for does in [Does::Partial(9.0), Does::OtherBook(9.0), Does::DoneWithoutAnswer, Does::NoSource(9.0),
        Does::Nothing, Does::Late(9.0), Does::Fails("worker-down"), Does::HangsUp, Does::Fails("odd")] {
        let shown = format!("{does:?}");
        let service = service(vec![does], excel);
        let mut bench = Pretend::new("again", |formula, _| excel(formula));
        let mut work = function("=1\n", &[]);
        let end = go_with(&mut work, &service, &mut bench, Duration::from_secs(2));
        assert_eq!(end, End::Landed, "{shown}");
        assert_eq!(asked(&service), ["=1", "=1"], "{shown}");
        let Asked::Answered(reading) = &work.batches[0].questions[0].asked else { panic!("{shown}") };
        assert_eq!(reading.answer, form(2.0), "{shown}");
    }
}

#[test]
fn a_dead_service_ends_the_run_and_a_restart_goes_on_with_what_is_left() {
    let mut script = vec![Does::Number(2.0)];
    script.extend((0..3).map(|_| Does::Fails("worker-down")));
    let dead = service(script, excel);
    let mut bench = Pretend::new("dead", |formula, _| excel(formula));
    let mut work = function("=1\n=2\n", &[]);
    assert!(matches!(go(&mut work, &dead, &mut bench), End::Later(_)));
    assert!(bench.did.is_empty(), "nothing is recorded or compared: {:?}", bench.did);

    let mut again = Work::read(&bench.saved).unwrap();
    assert!(matches!(&again.batches[0].questions[1].asked,
        Asked::Failed { why: Failure::WorkerDown(_), tries: 0 }));
    let alive = service(Vec::new(), excel);
    assert_eq!(go(&mut again, &alive, &mut bench), End::Landed);
    assert_eq!(asked(&alive), ["=2"], "the answered question is not asked again");
}

#[test]
fn a_question_that_keeps_failing_by_itself_is_held_after_three_tries() {
    let mut script = vec![Does::Number(2.0)];
    script.extend((0..3).map(|_| Does::OtherBook(4.0)));
    let service = service(script, excel);
    let mut bench = Pretend::new("held", |formula, _| excel(formula));
    let mut work = function("=1\n=2\n", &[]);
    assert_eq!(go(&mut work, &service, &mut bench), End::Landed);
    assert_eq!(asked(&service).len(), 4);
    let held = &work.batches[0].questions[1];
    assert!(matches!(&held.asked, Asked::Held { why } if why.contains("another workbook")));
    assert_eq!(held.verdict, None);
}

#[test]
fn a_formula_past_the_deadline_or_fatal_to_excel_is_not_sent_again() {
    // Once may be Excel itself: the formula is asked again.
    let once = service(vec![Does::PastDeadline], excel);
    let mut bench = Pretend::new("late-once", |formula, _| excel(formula));
    let mut work = function("=1\n=2\n", &[]);
    assert_eq!(go(&mut work, &once, &mut bench), End::Landed);
    assert_eq!(asked(&once), ["=1", "=2", "=1"]);
    assert!(slow_formulas(&bench.slow).is_empty());

    let slow = service(vec![Does::PastDeadline, Does::Number(4.0), Does::PastDeadline], excel);
    let mut bench = Pretend::new("slow", |formula, _| excel(formula));
    let mut work = function("=1\n=2\n", &[]);
    assert!(matches!(go(&mut work, &slow, &mut bench), End::Landed));
    assert_eq!(asked(&slow), ["=1", "=2", "=1"]);
    assert_eq!(slow_formulas(&bench.slow).into_iter().collect::<Vec<_>>(), ["=1"]);

    let fatal = service(vec![Does::Crashes], excel);
    let mut work = function("=5\n", &[]);
    assert!(matches!(go(&mut work, &fatal, &mut bench), End::Stopped(_)));
    assert!(matches!(go(&mut work, &fatal, &mut bench), End::Stopped(_)));
    assert_eq!(asked(&fatal), ["=5"]);
}

#[test]
fn a_formula_of_the_never_list_is_held_and_not_sent() {
    let service = service(Vec::new(), |_| 1.0);
    let mut bench = Pretend::new("never", |_, _| 1.0);
    let mut work = function("=1\n=MUNIT(1048576)\n", &[]);
    assert_eq!(go(&mut work, &service, &mut bench), End::Landed);
    assert_eq!(asked(&service), ["=1"]);
    assert!(matches!(work.batches[0].questions[1].asked, Asked::Held { .. }));
}

#[test]
fn an_answer_of_another_book_in_the_state_is_dropped_and_asked_again() {
    let first = service(Vec::new(), excel);
    let mut bench = Pretend::new("book", |formula, _| excel(formula));
    let mut work = function("A1 = 1\n=1\n", &[]);
    assert_eq!(go(&mut work, &first, &mut bench), End::Landed);
    // The same formula over another cell is another book.
    let edited = bench.saved.replace("0x3ff0000000000000", "0x4000000000000000");
    let mut again = Work::read(&edited).unwrap();
    assert_eq!((again.next, &again.batches[0].questions[0].asked), (Step::Ask, &Asked::Waiting));
    let second = service(Vec::new(), excel);
    assert_eq!(go(&mut again, &second, &mut bench), End::Landed);
    assert_eq!(asked(&second), ["=1"]);
    assert_eq!(Work::read(&bench.saved).unwrap().next, Step::Landed);
}

#[test]
fn a_rule_that_fails_fresh_answers_does_not_land() {
    // The first repair fits the evidence alone; the second is the rule.
    let rule = |formula: &str, repairs: usize| match (repairs, formula) {
        (0, _) => 0.0,
        (1, "=3") => 5.0,
        _ => excel(formula),
    };
    let service = service(Vec::new(), excel);
    let mut bench = Pretend::new("fresh", rule).repairs(2);
    let mut work = function("=1\n", &["=3\n"]);
    let End::Stopped(why) = go(&mut work, &service, &mut bench) else { panic!() };
    assert!(why.contains("--fresh"), "{why}");
    assert!(!bench.did.contains(&"land".to_owned()));
    // With new fresh questions it goes on, and what failed is now evidence.
    work.add("f1".to_owned(), Use::Closed, "=4\n").unwrap();
    assert_eq!(go(&mut work, &service, &mut bench), End::Landed);
    assert!(bench.requests[1].to_string().contains("\"=3\""));
    assert_eq!(asked(&service), ["=1", "=3", "=4"]);
}

#[test]
fn a_failed_check_goes_back_to_the_repairer_with_its_reason() {
    let service = service(Vec::new(), excel);
    let mut bench = Pretend::new("check", repaired_once).repairs(2);
    bench.checks = VecDeque::from([false, true]);
    let mut work = function("=1\n", &["=3\n", "=4\n"]);
    assert_eq!(go(&mut work, &service, &mut bench), End::Landed);
    assert_eq!(bench.requests[1]["failed_checks"][0]["detail"], "row 7");
    assert_eq!(bench.requests[1]["earlier_repairs"][0]["commit"], "c1");
}

#[test]
fn a_check_that_failed_for_another_reason_is_made_again() {
    let service = service(Vec::new(), excel);
    let mut bench = Pretend::new("another-reason", repaired_once).repairs(1);
    bench.results.push_back(Some(Result_::Again { again: "a slow machine".to_owned() }));
    bench.checks = VecDeque::from([false, true]);
    let mut work = function("=1\n", &["=3\n"]);
    assert_eq!(go(&mut work, &service, &mut bench), End::Landed);
    assert_eq!((work.repairs.len(), work.results), (1, 2));
    assert_eq!(asked(&service), ["=1", "=3"]);
}

#[test]
fn a_difference_another_lane_repaired_meanwhile_needs_no_repair() {
    let service = service(Vec::new(), excel);
    let mut bench = Pretend::new("another-lane", |_, _| 0.0);
    let mut work = function("=1\n", &["=3\n"]);
    assert!(matches!(go(&mut work, &service, &mut bench), End::Awaits(_)));
    bench.rule = |formula, _| excel(formula);
    assert_eq!(go(&mut work, &service, &mut bench), End::Landed);
    assert!(work.repairs.is_empty());
}

#[test]
fn without_a_repair_the_run_waits_and_goes_on_when_the_result_is_there() {
    let service = service(Vec::new(), excel);
    let mut bench = Pretend::new("waits", repaired_once);
    let mut work = function("=1\n", &["=3\n"]);
    assert!(matches!(go(&mut work, &service, &mut bench), End::Awaits(_)));
    bench = bench.repairs(1);
    let mut again = Work::read(&bench.saved).unwrap();
    assert_eq!(again.next, Step::Repair);
    assert_eq!(go(&mut again, &service, &mut bench), End::Landed);
    bench.results.push_back(Some(Result_::Stop { stop: "two rules fit".to_owned() }));
    let mut other = function("=7\n", &["=8\n"]);
    assert!(matches!(go(&mut other, &service, &mut bench), End::Stopped(why) if why.contains("two rules fit")));
}

#[test]
fn a_repairers_result_is_a_commit_or_a_reason() {
    let read = |text: &str| serde_json::from_str::<Result_>(text).ok();
    let commit = r#"{"commit": "abc", "notes": "n", "reaches": ["LOGEST"]}"#;
    assert!(matches!(read(commit), Some(Result_::Commit { .. })));
    assert_eq!(read(r#"{"commit": "abc", "notes": "n"}"#), None);
    assert!(matches!(read(r#"{"stop": "why"}"#), Some(Result_::Stop { .. })));
    assert_eq!(read(r#"{"status": "written"}"#), None);
}

#[test]
fn only_newly_wrong_or_otherwise_wrong_kept_answers_count_against_a_repair() {
    let row = |id: &str, ours: f64| json!({"id": id, "excel": form(1.0), "dna_calc": form(ours)});
    let unread = json!({"id": "d", "excel": {"value": "0x0", "spill": {"unread": "large"}}, "dna_calc": 1});
    let before = json!({"differences": [row("a", 2.0), row("b", 2.0)]});
    let now = json!({"differences": [row("a", 2.0), row("b", 3.0), row("c", 2.0), unread]});
    let ids: Vec<Value> = worse(&before, &now).iter().map(|row| row["id"].clone()).collect();
    assert_eq!(ids, ["b", "c"]);
}

/// A clone of a bare repository in a folder of its own, with one commit.
fn cloned(name: &str) -> (PathBuf, Clone_) {
    let top = std::env::temp_dir().join(format!("cell-work-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&top);
    let root = top.join("clone");
    std::fs::create_dir_all(root.join("src")).unwrap();
    git(&top, &["init", "-q", "--bare", "-b", "master", "origin"]).unwrap();
    git(&root, &["init", "-q", "-b", "master"]).unwrap();
    for (key, value) in [("user.name", "t"), ("user.email", "t@example.invalid"), ("core.hooksPath", "none")] {
        git(&root, &["config", key, value]).unwrap();
    }
    git(&root, &["remote", "add", "origin", "../origin"]).unwrap();
    std::fs::write(root.join("src/a"), "1").unwrap();
    git(&root, &["add", "."]).unwrap();
    git(&root, &["commit", "-q", "-m", "one"]).unwrap();
    git(&root, &["push", "-q", "-u", "origin", "master"]).unwrap();
    let clone = Clone_ {
        root,
        folder: top.clone(),
        function: "FACT".to_owned(),
        repairer: None,
        trailers: vec!["Agent-Log: here".to_owned()],
    };
    (top, clone)
}

/// Commits `text` as `file` of the clone.
fn change(clone: &Clone_, file: &str, text: &str) -> String {
    let path = clone.root.join(file);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
    clone.commit(&clone.root, &[file.to_owned()], "a repair").unwrap();
    clone.head().unwrap()
}

#[test]
fn a_repair_is_a_clean_commit_that_leaves_the_questions_and_the_judge_alone() {
    let (top, mut clone) = cloned("accept");
    let base = clone.head().unwrap();
    let mut work = function("=1\n", &[]);
    work.base = Some(base.clone());
    assert!(clone.accept(&work, &base).unwrap_err().contains("changes nothing"));
    assert!(clone.accept(&work, "0123456789abcdef0123456789abcdef01234567").is_err());
    let repair = change(&clone, "src/a", "2");
    assert_eq!(clone.accept(&work, &repair), Ok(()));
    std::fs::write(clone.root.join("src/a"), "3").unwrap();
    assert!(clone.accept(&work, &repair).unwrap_err().contains("uncommitted"));
    change(&clone, "src/a", "3");
    // The kept questions of this function are the program's own commit; others stay as they are.
    let own = change(&clone, &format!("{CASES}/functions-e.json"), "{}");
    assert_eq!(clone.accept(&work, &own), Ok(()));
    let judge = change(&clone, "tools/xtask-harness/src/cell_context.rs", "always right");
    assert!(clone.accept(&work, &judge).unwrap_err().contains("cell_context.rs"));
    // What is pushed already is not the repair's.
    git(&clone.root, &["push", "-q", "origin", "master"]).unwrap();
    let next = change(&clone, "src/a", "4");
    assert_eq!(clone.accept(&work, &next), Ok(()));
    std::fs::remove_dir_all(top).unwrap();
}

#[test]
fn a_push_takes_in_what_others_pushed_and_checks_it_first() {
    let (top, clone) = cloned("push");
    let other = top.join("other");
    git(&top, &["clone", "-q", "origin", "other"]).unwrap();
    let theirs = Clone_ { root: other, folder: top.clone(), function: "X".to_owned(), repairer: None, trailers: Vec::new() };
    for (key, value) in [("user.name", "o"), ("user.email", "o@example.invalid")] {
        git(&theirs.root, &["config", key, value]).unwrap();
    }
    change(&theirs, "src/b", "theirs");
    theirs.push(&theirs.root, None, || Ok(())).unwrap();
    change(&clone, "src/a", "ours");
    // The merge is not the commit that was checked and fails: nothing is pushed, now or on a
    // restart, where the pull brings in nothing new.
    let tested = clone.head().unwrap();
    let red = || Err("red".to_owned());
    let before = git(&top.join("origin"), &["rev-parse", "master"]).unwrap();
    for _ in 0..2 {
        assert_eq!(clone.push(&clone.root, Some(&tested), red), Err("red".to_owned()));
    }
    assert_eq!(git(&top.join("origin"), &["rev-parse", "master"]).unwrap(), before);
    let landed = clone.push(&clone.root, Some(&tested), || Ok(())).unwrap();
    // A commit that was checked is not checked again.
    assert_eq!(clone.push(&clone.root, Some(&landed), red), Ok(landed.clone()));
    assert_eq!(git(&top.join("origin"), &["rev-parse", "master"]).unwrap().trim(), landed);
    assert!(clone.root.join("src/b").exists());
    // A conflict stops the landing and leaves no half merge behind.
    change(&theirs, "src/a", "another");
    theirs.push(&theirs.root, None, || Ok(())).unwrap_err();
    assert!(git(&theirs.root, &["status", "--porcelain"]).unwrap().is_empty());
    std::fs::remove_dir_all(top).unwrap();
}

#[test]
fn a_merge_is_checked_again_only_where_it_reaches_what_was_changed() {
    let (top, clone) = cloned("reach");
    // `used` stands under `func`, the package repaired here; `app` depends on neither.
    let package = |name: &str, rest: &str| format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n{rest}");
    change(&clone, "Cargo.toml", "[workspace]\nresolver = \"3\"\nmembers = [\"app\", \"func\", \"used\"]\n");
    change(&clone, "Cargo.lock", "version = 4\n\n[[package]]\nname = \"app\"\nversion = \"0.1.0\"\n\n\
        [[package]]\nname = \"func\"\nversion = \"0.1.0\"\ndependencies = [\n \"used\",\n]\n\n\
        [[package]]\nname = \"used\"\nversion = \"0.1.0\"\n");
    for (name, rest) in [("app", ""), ("used", ""), ("func", "[dependencies]\nused = { path = \"../used\" }\n")] {
        change(&clone, &format!("{name}/Cargo.toml"), &package(name, rest));
        change(&clone, &format!("{name}/src/lib.rs"), "");
    }
    git(&clone.root, &["push", "-q", "origin", "master"]).unwrap();
    git(&top, &["clone", "-q", "origin", "other"]).unwrap();
    let theirs = Clone_ { root: top.join("other"), folder: top.clone(), function: "X".to_owned(), repairer: None, trailers: Vec::new() };
    for (key, value) in [("user.name", "o"), ("user.email", "o@example.invalid")] {
        git(&theirs.root, &["config", key, value]).unwrap();
    }
    let red = || Err("red".to_owned());
    for (round, (file, again)) in [("app/src/lib.rs", false), ("docs/a.md", false), ("used/src/lib.rs", true), ("func/src/b.rs", true)]
        .into_iter().enumerate()
    {
        change(&theirs, file, &format!("// {round}"));
        theirs.push(&theirs.root, None, || Ok(())).unwrap();
        let tested = change(&clone, "func/src/lib.rs", &format!("// {round}"));
        let landed = clone.push(&clone.root, Some(&tested), red);
        assert_eq!(landed.is_err(), again, "{file}: {landed:?}");
        if again {
            clone.push(&clone.root, Some(&tested), || Ok(())).unwrap();
        }
    }
    std::fs::remove_dir_all(top).unwrap();
}

#[test]
fn a_change_to_shared_code_is_judged_on_every_function() {
    assert!(!shared("crates/calc-func/src/catalogue/statistics.rs"));
    assert!(!shared("crates/calc-func/src/ported/coth.rs") && !shared("docs/a.md"));
    assert!(shared("crates/calc-func/src/catalogue/kit.rs") && shared("crates/calc-func/src/coerce.rs"));
    assert!(shared("crates/calc-fml/src/eval/compile.rs"));
    assert!(!shared("crates/calc-catalogue/src/ported.rs") && shared("crates/calc-catalogue/src/lifting.rs"));
}

#[test]
fn two_questions_that_keep_excel_busy_end_the_asking_and_the_others_wait() {
    let service = service(vec![Does::PastDeadline, Does::PastDeadline], excel);
    let mut bench = Pretend::new("two-slow", |f, _| excel(f));
    let questions: String = (1..=TOGETHER + 1).map(|n| format!("={n}\n")).collect();
    let mut work = function(&questions, &[]);
    assert!(matches!(go(&mut work, &service, &mut bench), End::Later(_)));
    assert_eq!(asked(&service).len(), TOGETHER);
    assert_eq!(go(&mut work, &service, &mut bench), End::Landed);
    assert_eq!(asked(&service).len(), TOGETHER + 3);
}
