//! The steps of a unit with pretend agents, a pretend Excel and a pretend clone.
use super::*;
use std::collections::VecDeque;

fn row(function: &str, state: State) -> Row {
    Row {
        function: function.to_owned(),
        family: "Bonds".to_owned(),
        state,
        read_by: String::new(),
        checked_by: String::new(),
        commit: String::new(),
        bead: "dc-test".to_owned(),
        note: String::new(),
    }
}

#[derive(Default)]
struct Pretend {
    answers: VecDeque<Value>,
    tests: VecDeque<bool>,
    refused: VecDeque<String>,
    excel_away: bool,
    reads_only: bool,
    did: Vec<String>,
    requests: Vec<Value>,
}

impl Hands for Pretend {
    fn save(&mut self, unit: &Unit) -> Result<(), String> {
        // The state on disk is the whole state: every step goes on from what is read back.
        let text = serde_json::to_string(unit).map_err(|e| e.to_string())?;
        serde_json::from_str::<Unit>(&text).map(drop).map_err(|e| e.to_string())
    }
    fn name(&self, role: Role) -> String {
        if self.reads_only && role == Role::Repairer {
            return String::new();
        }
        ["astra", "neon", "opus"][role as usize].to_owned()
    }
    fn agent(&mut self, role: Role, request: &Value) -> Result<Value, End> {
        self.did.push(format!("{role:?}"));
        self.requests.push(request.clone());
        self.answers.pop_front().ok_or(End::Later("no answer".to_owned()))
    }
    fn ask(&mut self, _: &mut Work) -> Result<(), End> {
        self.did.push("ask".to_owned());
        if self.excel_away { Err(End::Later("no Excel".to_owned())) } else { Ok(()) }
    }
    fn wrong(&mut self, _: &Unit) -> Result<Vec<Value>, String> {
        Ok(vec![json!({"id": "asked", "function": "PRICE", "formula": "=PRICE(1)"})])
    }
    fn baseline(&mut self, _: &Unit) -> Result<(String, Vec<Value>), String> {
        Ok(("base".to_owned(), Vec::new()))
    }
    fn accept(&mut self, _: &Unit, _: &str) -> Result<(), String> {
        self.refused.pop_front().map_or(Ok(()), Err)
    }
    fn test(&mut self, _: &Unit) -> Result<(Vec<Check>, String, Vec<Value>), String> {
        self.did.push("test".to_owned());
        let passed = self.tests.pop_front().unwrap_or(true);
        let check = Check { name: "check".to_owned(), passed, detail: json!("row 7") };
        Ok((vec![check], "head".to_owned(), Vec::new()))
    }
    fn revert(&mut self, _: &Unit) -> Result<(), String> {
        self.did.push("revert".to_owned());
        Ok(())
    }
    fn land(&mut self, _: &Unit) -> Result<(), String> {
        self.did.push("land".to_owned());
        Ok(())
    }
}

fn says(verdicts: &[(&str, &str)]) -> Value {
    let functions = verdicts.iter().map(|(function, verdict)| {
        json!({"function": function, "verdict": verdict, "why": format!("{verdict} because")})
    });
    json!({"functions": functions.collect::<Vec<_>>()})
}

fn commit(n: usize) -> Value {
    json!({"commit": format!("c{n}"), "notes": "simpler"})
}

fn go(rows: Vec<Row>, hands: &mut Pretend) -> (Unit, Result<(), End>) {
    let mut unit = Unit::new("U", rows);
    let end = unit_on(&mut unit, hands);
    (unit, end)
}

fn states(unit: &Unit) -> Vec<State> {
    unit.rows.iter().map(|row| row.state).collect()
}

#[test]
fn a_function_is_read_repaired_tested_checked_and_ticked() {
    let answers = [says(&[("PRICE", "rework"), ("YIELD", "fine")]), commit(1), says(&[("PRICE", "ok"), ("YIELD", "ok")])];
    let mut hands = Pretend { answers: answers.into(), ..Pretend::default() };
    let (unit, end) = go(vec![row("PRICE", State::Open), row("YIELD", State::Open)], &mut hands);
    assert_eq!(end, Ok(()));
    assert_eq!(hands.did, ["Reviewer", "Repairer", "test", "Checker", "land"]);
    assert_eq!(states(&unit), [State::Ticked, State::Ticked]);
    let price = &unit.rows[0];
    assert_eq!((price.read_by.as_str(), price.checked_by.as_str(), price.commit.as_str()), ("astra", "opus", "head"));
}

#[test]
fn a_function_read_as_fine_needs_only_the_second_model() {
    let mut hands = Pretend { answers: [says(&[("PRICE", "ok")])].into(), ..Pretend::default() };
    let (unit, _) = go(vec![row("PRICE", State::Check)], &mut hands);
    assert_eq!(hands.did, ["test", "Checker", "land"]);
    assert_eq!(states(&unit), [State::Ticked]);
}

#[test]
fn an_objection_goes_back_to_the_repairer_with_its_reason() {
    let answers = [commit(1), says(&[("PRICE", "again")]), commit(2), says(&[("PRICE", "ok")])];
    let mut hands = Pretend { answers: answers.into(), ..Pretend::default() };
    let (unit, end) = go(vec![row("PRICE", State::Repair)], &mut hands);
    assert_eq!((end, states(&unit)), (Ok(()), vec![State::Ticked]));
    assert_eq!(hands.requests[2]["functions"][0]["note"], "again because");
}

#[test]
fn repairs_that_never_pass_are_taken_back_and_the_unit_is_parked() {
    let mut hands = Pretend {
        answers: [commit(1), commit(2), commit(3)].into(),
        tests: [false, false, false].into(),
        ..Pretend::default()
    };
    let (unit, end) = go(vec![row("PRICE", State::Repair)], &mut hands);
    assert_eq!(end, Ok(()));
    assert_eq!(hands.did, ["Repairer", "test", "Repairer", "test", "Repairer", "test", "revert", "land"]);
    assert_eq!(states(&unit), [State::Parked]);
    assert!(unit.rows[0].note.contains("did not pass") && unit.checked.is_none());
    assert_eq!(hands.requests[1]["failed_checks"][0]["detail"], "row 7");
}

#[test]
fn a_rejected_change_takes_the_ticks_given_beside_it_back() {
    let verdict = || says(&[("PRICE", "reject"), ("YIELD", "ok")]);
    let answers = [commit(1), verdict(), commit(2), verdict(), commit(3), verdict()];
    let mut hands = Pretend { answers: answers.into(), ..Pretend::default() };
    let (unit, _) = go(vec![row("PRICE", State::Repair), row("YIELD", State::Repair)], &mut hands);
    assert_eq!(states(&unit), [State::Parked, State::Parked]);
    assert_eq!(unit.rows[0].note, "reject because");
    assert!(hands.did.ends_with(&["revert".to_owned(), "land".to_owned()]));
}

#[test]
fn what_is_only_unfinished_is_parked_and_the_rest_ticked() {
    let verdict = || says(&[("PRICE", "again"), ("YIELD", "ok")]);
    let answers = [commit(1), verdict(), commit(2), verdict(), commit(3), verdict()];
    let mut hands = Pretend { answers: answers.into(), ..Pretend::default() };
    let (unit, _) = go(vec![row("PRICE", State::Repair), row("YIELD", State::Repair)], &mut hands);
    assert_eq!(states(&unit), [State::Parked, State::Ticked]);
    assert!(!hands.did.contains(&"revert".to_owned()));
}

#[test]
fn a_refused_commit_is_a_failed_round_and_not_the_end_of_the_run() {
    let mut hands = Pretend {
        answers: [commit(1), commit(2), says(&[("PRICE", "ok")])].into(),
        refused: ["it changes the harness".to_owned()].into(),
        ..Pretend::default()
    };
    let (unit, end) = go(vec![row("PRICE", State::Repair)], &mut hands);
    assert_eq!((end, states(&unit)), (Ok(()), vec![State::Ticked]));
    assert_eq!(hands.requests[1]["failed_checks"][0]["detail"], "it changes the harness");
}

#[test]
fn the_answers_to_a_readers_questions_reach_the_repairer_and_the_checker() {
    let mut read = says(&[("PRICE", "rework")]);
    read["questions"] = json!(["A1 = 3\n=PRICE(A1)\n"]);
    let mut asks = says(&[("PRICE", "ok")]);
    asks["questions"] = json!(["=PRICE(2)\n"]);
    let mut hands =
        Pretend { answers: [read, commit(1), asks, says(&[("PRICE", "ok")])].into(), ..Pretend::default() };
    let (unit, end) = go(vec![row("PRICE", State::Open)], &mut hands);
    assert_eq!(end, Ok(()));
    assert_eq!(hands.did, ["Reviewer", "ask", "Repairer", "test", "Checker", "ask", "test", "Checker", "land"]);
    assert_eq!(hands.requests[1]["differences"]["PRICE"]["count"], 1);
    assert_eq!(unit.questions.batches.len(), 2);
}

#[test]
fn without_excel_the_unit_waits_where_it_is_and_no_agent_is_run_twice() {
    let mut read = says(&[("PRICE", "fine")]);
    read["questions"] = json!(["=PRICE(1)\n"]);
    let mut hands = Pretend { answers: [read, says(&[("PRICE", "ok")])].into(), excel_away: true, ..Pretend::default() };
    let (mut unit, end) = go(vec![row("PRICE", State::Open)], &mut hands);
    assert!(matches!(end, Err(End::Later(_))));
    assert_eq!(unit.at, At::Ask);
    hands.excel_away = false;
    assert_eq!(unit_on(&mut unit, &mut hands), Ok(()));
    assert_eq!(hands.did, ["Reviewer", "ask", "ask", "test", "Checker", "land"]);
}

#[test]
fn an_answer_about_other_functions_or_in_another_form_ticks_nothing() {
    for answer in [says(&[("YIELD", "ok")]), says(&[]), json!({"functions": "all ok"}),
        says(&[("PRICE", "ok"), ("PRICE", "ok")]), says(&[("PRICE", "fine")])] {
        let mut hands = Pretend { answers: [answer].into(), ..Pretend::default() };
        let (unit, end) = go(vec![row("PRICE", State::Check)], &mut hands);
        assert!(matches!(end, Err(End::Later(_))));
        assert_eq!(states(&unit), [State::Check]);
    }
}

#[test]
fn nobody_checks_what_they_wrote_or_read_first() {
    let mut own = row("PRICE", State::Check);
    own.read_by = "opus".to_owned();
    let rows = [own.clone(), row("YIELD", State::Check)];
    let wanted = Wanted { size: 4, checker: "opus".to_owned(), ..Wanted::default() };
    assert_eq!(next_unit(&rows, &wanted, &BTreeSet::new()), [rows[1].clone()]);
    let (_, end) = go(vec![own], &mut Pretend::default());
    assert!(matches!(end, Err(End::Stopped(_))));
}

#[test]
fn units_hold_one_family_and_one_state_and_leave_out_what_is_done() {
    let mut other = row("SUM", State::Open);
    other.family = "Aggregates".to_owned();
    let rows = [row("A", State::Open), other, row("B", State::Repair), row("C", State::Open),
        row("D", State::Ticked), row("E", State::Parked), row("F", State::Deferred)];
    let mut wanted = Wanted { size: 4, ..Wanted::default() };
    let mut tried = BTreeSet::new();
    let mut units = Vec::new();
    loop {
        let unit: Vec<String> = next_unit(&rows, &wanted, &tried).into_iter().map(|r| r.function).collect();
        if unit.is_empty() {
            break;
        }
        tried.extend(unit.iter().cloned());
        units.push(unit.join(" "));
    }
    assert_eq!(units, ["B", "A C", "SUM"]);
    wanted.parked = true;
    assert_eq!(next_unit(&rows, &wanted, &tried)[0].state, State::Repair);
    wanted = Wanted { size: 4, recheck: true, functions: vec!["D".to_owned()], ..Wanted::default() };
    assert_eq!(next_unit(&rows, &wanted, &BTreeSet::new())[0].state, State::Open);
}

#[test]
fn the_list_reads_back_as_written_and_a_broken_one_is_refused() {
    let mut first = row("BETA.INV", State::Parked);
    first.note = "two\tcolumns\nand lines".to_owned();
    let text = write_list(&[first, row("SUM", State::Ticked)]);
    let rows = read_list(&text).unwrap();
    assert_eq!(rows[0].note, "two columns and lines");
    assert_eq!(write_list(&rows), text);
    let twice = write_list(&[row("SUM", State::Open), row("SUM", State::Open)]);
    for broken in ["", twice.as_str(), &text.replace("parked", "nearly"), &text.replace("dc-test\t", "")] {
        assert!(read_list(broken).is_err());
    }
}

#[test]
fn leftovers_name_the_kind_of_difference_and_replace_only_ticked_functions() {
    let answer = |bits: u64| json!({"value": format!("0x{bits:016x}"), "spill": null});
    let one = 1f64.to_bits();
    let mut unit = Unit::new("U", vec![row("PRICE", State::Ticked), row("YIELD", State::Parked)]);
    let case = |id: &str, function: &str, ours: Value| {
        json!({"id": id, "function": function, "formula": "=X(1)", "excel": answer(one), "dna_calc": ours})
    };
    unit.differences = vec![case("a", "PRICE", answer(one + 1)), case("b", "PRICE", json!({"value": "error:Num"})),
        case("c", "YIELD", answer(one))];
    let old = format!("{LEFT_HEAD}\nPRICE\tother\tdc-test\told\t=\t1\t2\nYIELD\tother\tdc-test\tkept\t=\t1\t2\n");
    let new = leftovers(&old, &unit);
    let starts: Vec<String> = new.lines().skip(1).map(|l| l.split('\t').take(4).collect::<Vec<_>>().join(" ")).collect();
    assert_eq!(starts, ["PRICE last-bit dc-test a", "PRICE other dc-test b", "YIELD other dc-test kept"]);
}

#[test]
fn only_ticked_functions_have_their_leftovers_judged_again() {
    let rows = || vec![row("PRICE", State::Ticked), row("YIELD", State::Check), row("DISC", State::Ticked)];
    assert_eq!(ticked(rows(), &[]).unwrap().functions(), ["PRICE", "DISC"]);
    assert_eq!(ticked(rows(), &["DISC".to_owned()]).unwrap().functions(), ["DISC"]);
    assert!(ticked(rows(), &["YIELD".to_owned()]).err().unwrap().contains("YIELD"));
}

#[test]
fn leftovers_show_no_folder_of_the_excel_machine() {
    let mut unit = Unit::new("U", vec![row("INFO", State::Ticked)]);
    unit.differences = vec![json!({"id": "a", "function": "INFO", "formula": "=INFO(\"directory\")",
        "excel": {"value": "text:D:\\Work\\Somebody\\", "spill": null}, "dna_calc": {"value": "error:NA", "spill": null}})];
    let new = leftovers(LEFT_HEAD, &unit);
    assert!(new.contains("names a folder, not shown") && !new.contains("Somebody"), "{new}");
    assert!(new.contains("error:NA"));
}

#[cfg(unix)]
#[test]
fn an_agent_that_does_not_end_is_ended_with_what_it_started() {
    let mark = std::env::temp_dir().join(format!("cells-sweep-{}", std::process::id()));
    let script = format!("(sleep 2; touch {}) & wait", mark.display());
    let ended = run_limited(Command::new("sh").args(["-c", &script]), Duration::from_millis(300)).unwrap();
    assert!(!ended);
    std::thread::sleep(Duration::from_millis(2500));
    assert!(!mark.exists());
}

#[test]
fn a_printed_answer_is_the_json_alone() {
    let answer = says(&[("PRICE", "ok")]);
    for text in [answer.to_string(), format!("```json\n{answer}\n```\n")] {
        assert_eq!(printed(&text).unwrap(), answer);
    }
    assert!(printed(&format!("I read it. {answer}")).is_err() && printed("").is_err());
}

#[test]
fn a_run_that_only_reads_puts_what_needs_a_repair_back_on_the_list() {
    let mut hands = Pretend { answers: [says(&[("PRICE", "again"), ("YIELD", "ok")])].into(), reads_only: true, ..Pretend::default() };
    let (unit, end) = go(vec![row("PRICE", State::Check), row("YIELD", State::Check)], &mut hands);
    assert_eq!((end, states(&unit)), (Ok(()), vec![State::Repair, State::Ticked]));
    assert_eq!((unit.rows[0].read_by.as_str(), unit.rows[0].note.as_str()), ("opus", "again because"));
    let mut hands = Pretend { answers: [says(&[("PRICE", "rework")])].into(), reads_only: true, ..Pretend::default() };
    let (unit, _) = go(vec![row("PRICE", State::Open)], &mut hands);
    assert_eq!((hands.did, states(&unit)), (vec!["Reviewer".to_owned(), "land".to_owned()], vec![State::Repair]));
}

/// The old list had left out eight functions, NOW and RAND among them.
#[test]
fn the_list_holds_every_worksheet_function_and_nothing_else() {
    let rows = read_list(include_str!("../../../../../crates/calc-func/function-sweep.tsv")).unwrap();
    let listed: BTreeSet<&str> = rows.iter().map(|row| row.function.as_str()).collect();
    let declared: BTreeSet<&str> = calc_catalogue::declarations()
        .filter(|declared| declared.notation() == calc_catalogue::Notation::Call)
        .map(|declared| declared.spelling().trim_start_matches("_EUROTOOL."))
        .collect();
    assert_eq!(listed.symmetric_difference(&declared).collect::<Vec<_>>(), Vec::<&&str>::new());
}

#[test]
fn two_runs_that_tick_neighbouring_rows_both_keep_theirs() {
    let base = std::env::temp_dir().join(format!("cells-sweep-git-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let (one, two) = (base.join("one"), base.join("two"));
    let list = |states: [State; 2]| write_list(&[row("PRICE", states[0]), row("YIELD", states[1])]);
    let put = |root: &Path, file: &str, text: &str| {
        std::fs::write(root.join(file), text).unwrap();
        git(root, &["add", "-A"]).unwrap();
        git(root, &["commit", "-q", "-m", "x"]).unwrap();
    };
    std::fs::create_dir_all(&base).unwrap();
    git(&base, &["init", "-q", "--bare", "-b", "master", "origin.git"]).unwrap();
    for name in ["one", "two"] {
        git(&base, &["clone", "-q", "origin.git", name]).unwrap();
        for (key, value) in [("user.name", "t"), ("user.email", "t@example.invalid"), ("commit.gpgsign", "false")] {
            git(&base.join(name), &["config", key, value]).unwrap();
        }
        if name == "one" {
            std::fs::create_dir_all(one.join("crates/calc-func")).unwrap();
            put(&one, LIST, &list([State::Check, State::Check]));
            git(&one, &["push", "-q", "origin", "HEAD:master"]).unwrap();
        }
    }
    put(&one, LIST, &list([State::Ticked, State::Check]));
    git(&one, &["push", "-q", "origin", "HEAD:master"]).unwrap();
    put(&two, LIST, &list([State::Check, State::Ticked]));
    pull_lists(&two).unwrap();
    // Master's list stands; the caller writes its own rows into it.
    assert_eq!(std::fs::read_to_string(two.join(LIST)).unwrap(), list([State::Ticked, State::Check]));
    // An edit that lost the race is made again on what master holds then.
    let clone = Clone_ { root: two.clone(), folder: base.clone(), function: String::new(), repairer: None, trailers: Vec::new() };
    let tries = std::cell::Cell::new(0);
    super::put(&clone, &[LEFT], "dc-test: left", || {
        tries.set(tries.get() + 1);
        if tries.get() == 1 {
            put(&one, LEFT, "theirs\n");
            git(&one, &["push", "-q", "origin", "HEAD:master"]).unwrap();
        }
        let held = std::fs::read_to_string(two.join(LEFT)).unwrap_or_default();
        super::put_text(&two, LEFT, &format!("{}ours\n", held.replace("ours\n", "")))
    })
    .unwrap();
    git(&one, &["pull", "-q"]).unwrap();
    assert_eq!((tries.get(), std::fs::read_to_string(one.join(LEFT)).unwrap()), (2, "theirs\nours\n".to_owned()));
    // A conflict anywhere else is left to a person, with nothing half merged.
    put(&one, "code.rs", "one");
    git(&one, &["push", "-q", "origin", "HEAD:master"]).unwrap();
    put(&two, "code.rs", "two");
    assert!(pull_lists(&two).is_err());
    assert_eq!(git(&two, &["status", "--porcelain"]).unwrap(), "");
    std::fs::remove_dir_all(&base).unwrap();
}

#[test]
fn work_landed_elsewhere_still_needs_another_model_than_its_writer() {
    let mut rows = [row("PRICE", State::Repair), row("YIELD", State::Ticked)];
    landed(&mut rows, "claude", "a new rule", &["PRICE".to_owned()]).unwrap();
    let mut wanted = Wanted { size: 4, checker: "claude".to_owned(), ..Wanted::default() };
    assert!(next_unit(&rows, &wanted, &BTreeSet::new()).is_empty());
    wanted.checker = "astra".to_owned();
    assert_eq!(next_unit(&rows, &wanted, &BTreeSet::new())[0].state, State::Check);
    assert!(landed(&mut rows, "claude", "", &["YIELD".to_owned()]).is_err());
}
