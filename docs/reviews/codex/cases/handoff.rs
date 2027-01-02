//! Worksheet counterparts to ArrayHandoff.tla and WorkerSlots.lean.
use super::{Arc, CellKey, HostSession, MemorySource, blank_package, calculated};
use calc_host::{
    CalcEvent, CompletionOutcome, FormulaForm, HostProgress, HostState, Interest, ProjectedValue,
    ProjectionRequest, SkinIntent, WorkBudget, project, value::GridArea,
};

mod boundary;
mod crossing;
mod empty;
mod obstruction;
mod readings;
mod revisions;
mod same_count;
mod sorted;
mod visibility;

fn session(bytes: Vec<u8>, threads: usize, small: bool) -> HostSession {
    let options = calc_host::HostOptions {
        locale: calc_host::FormatProfile::for_culture("en-US"),
        ..Default::default()
    };
    let mut state = HostState::open(
        Arc::new(MemorySource::new(bytes)),
        &Default::default(),
        options,
    )
    .unwrap();
    state.set_threads(threads);
    if small {
        state.set_parallel_minimum(1, 1);
    }
    HostSession::new(state)
}

fn send(book: &mut HostSession, intent: SkinIntent) {
    let reply = book.dispatch(intent);
    assert!(reply.accepted(), "{reply:?}");
    assert!(
        !matches!(
            reply.recalc,
            Some(HostProgress::Failed(_) | HostProgress::Waiting { .. })
        ),
        "{reply:?}"
    );
}

fn settle(book: &mut HostSession) -> usize {
    let mut steps = 0;
    while book.has_pending_calculation() {
        assert!(steps < 8192, "worksheet did not settle");
        let progress = book.advance_calculation();
        assert!(
            matches!(
                progress,
                HostProgress::Calculating { .. }
                    | HostProgress::Published(_)
                    | HostProgress::Current
            ),
            "{progress:?}"
        );
        steps += 1;
    }
    assert!(!book.has_unfinished_calculation());
    assert_eq!(book.host().calculation_state(), 0);
    steps
}

fn observed(book: &mut HostSession) -> Vec<CellKey> {
    book.take_calculation_events();
    send(book, SkinIntent::CalculateObserved);
    settle(book);
    observed_cells(book, true)
}

fn observed_cells(book: &mut HostSession, workers: bool) -> Vec<CellKey> {
    // An early publication can include a prefix of this same trace.
    let trace = book
        .take_calculation_events()
        .into_iter()
        .rev()
        .find_map(|event| match event {
            CalcEvent::ExecutionObserved(trace) => Some(trace),
            _ => None,
        })
        .unwrap();
    assert!(trace.total_entries > 0);
    trace
        .bands
        .into_iter()
        .filter(|b| b.workers == workers)
        .flat_map(|b| b.cells)
        .collect()
}

#[test]
fn scroll() {
    let turns = std::fs::read_to_string(std::env::var("VIEWPORT_TURNS").unwrap()).unwrap();
    assert_eq!(turns.lines().count(), 256);
    let mut book = session(blank_package(), 4, true);
    let id = book.host().sheets()[0].id();
    let key = |c| CellKey::new(id, 1, c).unwrap();
    let view = |c| Interest::Area(GridArea::cell(key(c)));
    let lengths = [2048u32, 16384, 16385];
    for (i, n) in lengths.into_iter().enumerate() {
        send(
            &mut book,
            SkinIntent::EnterCell {
                at: key(i as u32 + 1),
                text: format!("=SUM(SEQUENCE({n}))"),
            },
        );
        settle(&mut book);
    }
    let subscription = book.subscribe(view(2), Box::new(|_| {})).unwrap();
    book.set_calculation_budget(WorkBudget::evaluations(1));
    for (mask, expected) in turns.lines().enumerate() {
        book.take_calculation_events();
        for i in 0..8 {
            let interest = view(2 + ((mask >> i) & 1) as u32);
            send(
                &mut book,
                SkinIntent::SetInterest {
                    subscription,
                    interest,
                },
            );
            if i == 0 {
                send(&mut book, SkinIntent::CalculateObserved);
            } else {
                assert!(book.has_pending_calculation());
                assert!(matches!(
                    book.advance_calculation(),
                    HostProgress::Calculating { .. }
                ));
            }
        }
        settle(&mut book);
        let actual: String = observed_cells(&mut book, false)
            .iter()
            .take(8)
            .map(|k| char::from(b'0' + k.column() as u8))
            .collect();
        assert_eq!(actual, expected, "view choices {mask:08b}");
        for (i, n) in lengths.into_iter().enumerate() {
            assert_eq!(
                calculated(&book, key(i as u32 + 1)),
                f64::from(n * (n + 1) / 2)
            );
        }
    }
}

#[test]
fn slots() {
    for n in [31, 32, 33, 63, 64, 65, 1023, 1024, 1025] {
        for (threads, small, slice) in [
            (1, true, false),
            (4, true, false),
            (4, false, false),
            (4, true, true),
        ] {
            let mut book = session(blank_package(), threads, small);
            let sheet = book.host().sheets()[0].id();
            let at = |r, c| CellKey::new(sheet, r, c).unwrap();
            let cells: Vec<_> = (1..=n).map(|r| at(r, 2)).collect();
            let mut entries = vec![(GridArea::cell(at(1, 1)), "11".into())];
            entries.extend(
                cells
                    .iter()
                    .enumerate()
                    .map(|(i, &k)| (GridArea::cell(k), format!("=$A$1*{}+7", i + 1).into())),
            );
            send(
                &mut book,
                SkinIntent::EnterEntries {
                    entries,
                    form: FormulaForm::Legacy,
                    regional: false,
                },
            );
            settle(&mut book);
            if slice {
                book.set_calculation_budget(WorkBudget::evaluations(64));
            }
            for (action, input) in [
                (
                    SkinIntent::EnterCell {
                        at: at(1, 1),
                        text: "29".into(),
                    },
                    29,
                ),
                (SkinIntent::Undo, 11),
                (SkinIntent::Redo, 29),
            ] {
                send(&mut book, action);
                settle(&mut book);
                for force in [false, true] {
                    if force {
                        let workers = observed(&mut book);
                        let pool = threads > 1 && !slice && (small || n >= 1024);
                        // ExecutionObservation retains at most the first 200 entries.
                        assert_eq!(workers.len(), if pool { cells.len().min(200) } else { 0 });
                    }
                    let page = project(
                        book.host(),
                        &ProjectionRequest {
                            cells: cells.clone(),
                        },
                    )
                    .unwrap();
                    assert_eq!(page.cells().len(), cells.len());
                    for (i, cell) in page.cells().iter().enumerate() {
                        assert_eq!(cell.at(), cells[i]);
                        let expected = (input * (i + 1) + 7) as f64;
                        assert!(
                            matches!(cell.value(), ProjectedValue::Calculated { value, .. } if value.as_number() == Some(expected)),
                            "{n} {i} {cell:?}"
                        );
                    }
                }
            }
        }
    }
}

// E4/Recursion counts nested calls across a wait. Let the innermost call
// read a literal, run a kernel longer than one quantum or discover an input.
// Use the command-line owner's stack, leaving the worker stacks alone.
#[test]
fn nested() {
    std::thread::Builder::new()
        .stack_size(256 << 20)
        .spawn(|| {
            calc_host::use_deep_stack_evaluation();
            let depths = [1, 3, 16, 31, 32, 33, 61, 62, 63, 64, 65, 70];
            for (threads, sliced) in [(1, false), (4, false), (4, true)] {
                for inner in ["$A$1", "SUM(SEQUENCE(1031,1,$A$1,1))", "INDIRECT(\"A2\")"] {
                    let mut book = session(blank_package(), threads, true);
                    if sliced {
                        book.set_calculation_budget(WorkBudget::evaluations(1));
                    }
                    let id = book.host().sheets()[0].id();
                    let key = |r, c| CellKey::new(id, r, c).unwrap();
                    let cells: Vec<_> = (1..=97).map(|r| key(r, 2)).collect();
                    let mut entries = vec![
                        (GridArea::cell(key(1, 1)), "11".into()),
                        (GridArea::cell(key(2, 1)), "=A1+0".into()),
                    ];
                    for (i, &at) in cells.iter().enumerate() {
                        let n = depths[i % depths.len()];
                        let text =
                            format!("=LET(f,LAMBDA(g,n,IF(n<=0,{inner},1+g(g,n-1))),f(f,{n}))+{i}");
                        entries.push((GridArea::cell(at), text.into()));
                    }
                    for (action, input) in [
                        (
                            SkinIntent::EnterEntries {
                                entries,
                                form: FormulaForm::Legacy,
                                regional: false,
                            },
                            11,
                        ),
                        (
                            SkinIntent::EnterCell {
                                at: key(1, 1),
                                text: "29".into(),
                            },
                            29,
                        ),
                        (SkinIntent::Undo, 11),
                        (SkinIntent::Redo, 29),
                        (SkinIntent::CalculateObserved, 29),
                    ] {
                        send(&mut book, action);
                        settle(&mut book);
                        let base = if inner.starts_with("SUM") {
                            1031 * (input + 515)
                        } else {
                            input
                        };
                        for (i, &at) in cells.iter().enumerate() {
                            assert_eq!(
                                calculated(&book, at),
                                (base + depths[i % depths.len()] + i) as f64
                            );
                        }
                    }
                    let workers = observed_cells(&mut book, true);
                    assert_eq!(!workers.is_empty(), threads > 1 && !sliced);
                }
            }
        })
        .unwrap()
        .join()
        .unwrap();
}

// Change a reference while calculation is Manual. The old order puts C1
// ahead of D1. The first dispatch must discover D1, then retry the array.
#[test]
fn switched_source() {
    use calc_host::CalcMode;
    for (old, want) in [(1, 87.), (4, 0.)] {
        for threads in [1, 4] {
            let mut book = session(blank_package(), threads, true);
            let id = book.host().sheets()[0].id();
            let key = |r, c| CellKey::new(id, r, c).unwrap();
            let put = |r, c, text: &str| SkinIntent::EnterCell {
                at: key(r, c),
                text: text.into(),
            };
            let entries = [
                (1, 1, "A2".to_owned()),
                (2, 1, old.to_string()),
                (3, 1, old.to_string()),
                (1, 2, "=A3+0".into()),
                (1, 4, "=A3*1".into()),
                (1, 5, "=SUM(C2:C4)".into()),
                (1, 6, "=E1*3+7".into()),
            ]
            .into_iter()
            .map(|(r, c, t)| (GridArea::cell(key(r, c)), t.into()))
            .collect();
            send(
                &mut book,
                SkinIntent::EnterEntries {
                    entries,
                    form: FormulaForm::Legacy,
                    regional: false,
                },
            );
            settle(&mut book);
            send(&mut book, put(1, 3, "=SEQUENCE(INDIRECT(A1),1,11,9)"));
            settle(&mut book);
            assert_eq!(calculated(&book, key(1, 5)), 87. - want);
            send(&mut book, SkinIntent::SetCalcMode(CalcMode::Manual));
            send(&mut book, put(1, 1, "D1"));
            send(&mut book, put(3, 1, &(5 - old).to_string()));
            for retry in [false, true] {
                let pool = observed(&mut book);
                if threads == 4 {
                    assert!(pool.contains(&key(1, 2)));
                    assert_eq!(pool.contains(&key(1, 4)), retry);
                } else {
                    assert!(pool.is_empty());
                }
                assert_eq!(calculated(&book, key(1, 5)), want);
                assert_eq!(calculated(&book, key(1, 6)), want * 3. + 7.);
            }
        }
    }
}

#[test]
fn arrays() {
    let dump = std::fs::read_to_string(std::env::var("HANDOFF_DUMP").unwrap()).unwrap();
    let orders: std::collections::BTreeSet<_> = dump
        .lines()
        .filter_map(|s| s.strip_prefix("/\\ order = <<"))
        .collect();
    assert_eq!(orders.len(), 24);
    let mut pooled = 0;
    let mut interruptions = 0;
    for order in orders {
        let mut cols = [0; 4];
        for (i, n) in order.trim_end_matches(">>").split(", ").enumerate() {
            cols[n.parse::<usize>().unwrap() - 1] = i as u32 + 2;
        }
        let [source, array, reader, _] = cols.map(|c| char::from(b'A' + c as u8 - 1));
        let formulas = [
            "=A1+0".to_string(),
            format!("=SEQUENCE(INDIRECT(\"{source}1\"),1,11,9)"),
            format!("=SUM(INDIRECT(\"{array}1:{array}4\"))"),
            format!("=INDIRECT(\"{reader}1\")*3+7"),
        ];
        let check = |book: &HostSession, height: usize| {
            let id = book.host().sheets()[0].id();
            let sum: usize = [11, 20, 29, 38][..height].iter().sum();
            for (c, want) in cols.into_iter().zip([height, 11, sum, sum * 3 + 7]) {
                assert_eq!(
                    calculated(book, CellKey::new(id, 1, c).unwrap()),
                    want as f64,
                    "{order} {c} height {height}"
                );
            }
            let cells = (2..=4)
                .map(|r| CellKey::new(id, r, cols[1]).unwrap())
                .collect();
            let tail = project(book.host(), &ProjectionRequest { cells }).unwrap();
            assert_eq!(tail.cells().len(), 3);
            for (i, cell) in tail.cells().iter().enumerate() {
                if i + 2 <= height {
                    let expected = [20., 29., 38.][i];
                    assert!(
                        matches!(cell.value(), ProjectedValue::Calculated { value, .. } if value.as_number() == Some(expected)),
                        "{cell:?}"
                    );
                } else {
                    assert!(matches!(cell.value(), ProjectedValue::Empty), "{cell:?}");
                }
            }
        };
        for (threads, sliced, visible) in [
            (1, false, false),
            (4, false, false),
            (4, true, false),
            (4, true, true),
        ] {
            let mut book = session(blank_package(), threads, true);
            let id = book.host().sheets()[0].id();
            let key = |c| CellKey::new(id, 1, c).unwrap();
            let mut entries = vec![(GridArea::cell(key(1)), "2".into())];
            entries.extend(
                [0, 2, 3].map(|i| (GridArea::cell(key(cols[i])), formulas[i].clone().into())),
            );
            if visible {
                book.subscribe(
                    Interest::Area(GridArea::cell(key(cols[3]))),
                    Box::new(|_| {}),
                )
                .unwrap();
            }
            if sliced {
                book.set_calculation_budget(WorkBudget::evaluations(1));
            }
            send(
                &mut book,
                SkinIntent::EnterEntries {
                    entries,
                    form: FormulaForm::Legacy,
                    regional: false,
                },
            );
            settle(&mut book);
            send(
                &mut book,
                SkinIntent::EnterCell {
                    at: key(cols[1]),
                    text: formulas[1].clone(),
                },
            );
            assert_eq!(book.host().model().definitions().arrays().count(), 1);
            settle(&mut book);
            check(&book, 2);
            let change = |height: usize| SkinIntent::EnterCell {
                at: key(1),
                text: height.to_string(),
            };
            for (action, height) in [
                (change(4), 4),
                (SkinIntent::Undo, 2),
                (SkinIntent::Redo, 4),
                (change(1), 1),
            ] {
                send(&mut book, action);
                settle(&mut book);
                check(&book, height);
                let workers = observed(&mut book);
                assert!(!workers.contains(&key(cols[1])));
                assert_eq!(!workers.is_empty(), threads > 1 && !sliced);
                if !workers.is_empty() {
                    pooled += 1;
                }
                check(&book, height);
            }
            let mut saved = vec![];
            book.save(&Default::default(), &mut saved).unwrap();
            let mut reopened = session(saved, threads, true);
            if sliced {
                reopened.set_calculation_budget(WorkBudget::evaluations(1));
            }
            send(&mut reopened, SkinIntent::Rebuild);
            settle(&mut reopened);
            check(&reopened, 1);
            if !sliced {
                continue;
            }
            send(&mut book, change(4));
            let cuts = settle(&mut book);
            assert!(cuts > 0);
            check(&book, 4);
            for cut in 0..cuts {
                for cancel in [false, true] {
                    send(&mut book, change(1));
                    settle(&mut book);
                    book.take_calculation_events();
                    send(&mut book, change(4));
                    for _ in 0..cut {
                        assert!(book.has_pending_calculation());
                        book.advance_calculation();
                    }
                    assert!(book.has_pending_calculation(), "{order} cut={cut}/{cuts}");
                    if cancel {
                        book.cancel_calculation();
                        assert!(!book.has_pending_calculation());
                        assert_eq!(book.advance_calculation(), HostProgress::Cancelled);
                        send(&mut book, SkinIntent::Recalculate);
                    } else {
                        send(&mut book, change(3));
                    }
                    settle(&mut book);
                    check(&book, if cancel { 4 } else { 3 });
                    let events = book.take_calculation_events();
                    let commands: Vec<_> = events
                        .iter()
                        .filter_map(|e| match e {
                            CalcEvent::Admitted(a) => Some(a.command),
                            _ => None,
                        })
                        .collect();
                    let ends: Vec<_> = events
                        .iter()
                        .filter_map(|e| match e {
                            CalcEvent::Completed(c) | CalcEvent::Superseded(c) => {
                                Some((c.command, c.outcome))
                            }
                            _ => None,
                        })
                        .collect();
                    assert_eq!(commands.len(), 2);
                    assert_ne!(commands[0], commands[1]);
                    let first = if cancel {
                        CompletionOutcome::Cancelled
                    } else {
                        CompletionOutcome::Superseded { by: commands[1] }
                    };
                    assert_eq!(
                        ends,
                        [
                            (commands[0], first),
                            (commands[1], CompletionOutcome::Complete)
                        ]
                    );
                    interruptions += 1;
                }
            }
        }
    }
    println!("24 layouts, {pooled} observed pool runs, {interruptions} interruptions");
    assert!(pooled > 0 && interruptions > 0);
}

// Resuming may not repeat the prefix of a name. Count calls separately
// from yields: a fast calculation can still do the same work many times.
#[test]
fn name_visits() {
    use calc_host::{CellEdit, NameScope};
    let visits = std::fs::read_to_string(std::env::var("NAME_VISITS").unwrap()).unwrap();
    assert_eq!(visits.lines().count(), 8);
    let mut matched = 0;
    let mut states = 0;
    for line in visits.lines() {
        let fields: Vec<u64> = line
            .split_whitespace()
            .map(|s| s.parse().unwrap())
            .collect();
        let [depth, once, twice]: [u64; 3] = fields.try_into().unwrap();
        for mode in ["guard", "local", "map", "capture"] {
            for budget in [
                WorkBudget::evaluations(1),
                WorkBudget::evaluations(64),
                WorkBudget::UNLIMITED,
            ] {
                let mut book = session(blank_package(), 4, true);
                book.set_calculation_budget(budget);
                let sheet = book.host().sheets()[0].id();
                let key = |r, c| CellKey::new(sheet, r, c).unwrap();
                let put = |c, text: &str| SkinIntent::EnterCell {
                    at: key(1, c),
                    text: text.into(),
                };
                send(&mut book, put(1, "1"));
                settle(&mut book);
                let edits = (0..=depth)
                    .map(|i| {
                        let prev = format!("Step_{}", i.saturating_sub(1));
                        let formula = if i == 0 {
                            "=Sheet1!$A$1+0".into()
                        } else if mode == "local" {
                            format!("=LET(term,{prev},IF(term=1,1,term+1))")
                        } else {
                            format!("=IF({prev}=1,1,{prev}+1)")
                        };
                        CellEdit::SetName {
                            scope: NameScope::Workbook,
                            name: format!("Step_{i}").into(),
                            formula: Some(formula.into()),
                        }
                    })
                    .collect();
                send(&mut book, SkinIntent::Edit { edits });
                settle(&mut book);
                let (formula, size) = match mode {
                    "map" => (format!("=MAP(SEQUENCE(4),LAMBDA(idx,idx+Step_{depth}))"), 4),
                    "capture" => (
                        format!("=LET(inc,Step_{depth},MAP(SEQUENCE(4),LAMBDA(idx,idx+inc)))"),
                        4,
                    ),
                    _ => (format!("=Step_{depth}+1"), 1),
                };
                for (op, input) in [
                    (put(2, &formula), 1),
                    (put(1, "2"), 2),
                    (SkinIntent::Undo, 1),
                    (SkinIntent::Redo, 2),
                ] {
                    let edit = matches!(op, SkinIntent::EnterCell { .. }) && input == 2;
                    send(&mut book, op);
                    let steps = settle(&mut book);
                    let base = if input == 1 { 1 } else { depth + 2 };
                    for r in 1..=size {
                        assert_eq!(calculated(&book, key(r, 2)), (base + u64::from(r)) as f64);
                    }
                    let view = book.host().name_invocation_view(key(1, 2)).unwrap();
                    let calls = view.invocations.len() as u64 + view.omitted;
                    let per_use = if input == 1 || mode == "local" {
                        once
                    } else {
                        twice
                    };
                    let limit = if mode == "map" { 4 * per_use } else { per_use };
                    // Sharing a pure name could improve the bound. Report that separately.
                    assert!(
                        calls > 0 && calls <= limit,
                        "{mode} {depth} {budget:?}: {calls} vs {limit}"
                    );
                    if depth == 13 && edit {
                        println!("{mode} {budget:?}: {calls} calls, {steps} more steps");
                    }
                    matched += usize::from(calls == limit);
                    states += 1;
                }
            }
        }
    }
    println!("{matched} of {states} name counts matched the no-sharing model exactly");
}
