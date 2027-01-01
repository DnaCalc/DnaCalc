//! What the reviewer of docs/reviews/codex found on 1 January 2027, with the reviewer's own cases: saved-site-order.md,
//! appended-subtotal.md, saved-filter-range.md, filter-extra-color.md, color-sort-heading.md, pasted-fill-result.md,
//! solver-spill-maximum.md, seek-length.md, undo-length.md and saved-spill-range.md.

use calc_host::{HostSession, MemorySource, blank_package, value::CellKey};
use calc_skin::{
    grid::{Area, Key, Sheet},
    *,
};
use calc_skin_host::{SkinHost, WireSession};
use std::sync::Arc;

const BUDGET: Budget = Budget {
    cells: 1024,
    nodes: 1024,
    edges: 1024,
    bytes: 1 << 20,
    millis: 10000,
};

fn blank() -> (SkinHost, Sheet) {
    let session = HostSession::open(
        Arc::new(MemorySource::new(blank_package())),
        &Default::default(),
        Default::default(),
    )
    .unwrap();
    let sheet = Sheet::of(session.host().sheets()[0].id());
    (SkinHost::new(session), sheet)
}

fn edits(host: &SkinHost, port: &impl WorkbookPort) -> impl FnMut(Vec<Change>) -> Result<(), Refusal> {
    let mut seq = 0;
    move |changes| {
        seq += 1;
        let stamp = port.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
        let result = port.commit(Batch {
            id: seq.to_string(),
            workbook: Some(stamp.workbook),
            base: Some(stamp.model),
            expects: vec![],
            selection_seq: None,
            label: None,
            changes,
        });
        while host.advance() {}
        result.map(|_| ())
    }
}

fn open_books<const N: usize>(files: [(&str, Vec<u8>); N]) -> [WireSession; N] {
    use calc_host::portability::{HostKind, HostProfile};
    use std::{cell::RefCell, rc::Rc};

    let runtime = calc_host::automation::HostRuntime::new();
    files.map(|(name, file)| {
        let bytes = Arc::new(MemorySource::new(file));
        let session = HostSession::open_named(bytes, &Default::default(), Default::default(), name).unwrap();
        let id = runtime.adopt(Rc::new(RefCell::new(session)));
        let host = SkinHost::attach(runtime.clone(), id, false, HostProfile::new(HostKind::local())).unwrap();
        let window = WireSession::from_host(host);
        window.welcome().unwrap();
        window
    })
}

fn enter(book: &mut HostSession, at: CellKey, text: &str) {
    use calc_host::{SkinIntent, Unobserved, WorkBudget};
    assert!(book.dispatch(SkinIntent::EnterCell { at, text: text.into() }).accepted());
    while book.has_pending_calculation() {
        book.advance(WorkBudget::UNLIMITED, &mut Unobserved);
    }
}

fn calculated(book: &HostSession, cell: CellKey) -> f64 {
    use calc_host::{ProjectedValue, ProjectionRequest};
    let page = calc_host::project(book.host(), &ProjectionRequest { cells: vec![cell] }).unwrap();
    let held = page.cells()[0].value();
    assert!(matches!(held, ProjectedValue::Calculated { .. }));
    held.shown().unwrap().as_number().unwrap()
}

fn reopen_survey(host: &SkinHost) -> SkinHost {
    let mut bytes = Vec::new();
    host.with_session(SelectionCause::Open, |b| b.save_copy(&Default::default(), &mut bytes).unwrap());
    let mut back = HostSession::open(Arc::new(MemorySource::new(bytes)), &Default::default(), Default::default()).unwrap();
    assert!(back.dispatch(calc_host::SkinIntent::Rebuild).accepted());
    while back.has_pending_calculation() { back.advance_calculation(); }
    SkinHost::new(back)
}

// Reapplying the last sort without editing either row leaves the first sighting first. After a file, an entry with a comma
// is two entries, as in Excel 16.0.20729 (set 27), so that the site is not in the list any more.
#[test]
fn saved_site_order() {
    use calc_skin::query::Query;
    let connect = |h: &SkinHost| h.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    let mut differences = Vec::new();
    for table in [true, false] {
        for site in ["Wood East", "Wood, East"] {
            let (host, sheet) = blank();
            let port = connect(&host);
            let mut commit = edits(&host, &port);
            let at = |r, c| Key(sheet.0, sheet.1, r, c);
            let put = |r, c, text: &str| Change::Model(ModelChange::Enter { at: at(r, c), text: text.into(), over: false });
            commit(vec![
                put(1, 1, "Site"), put(1, 2, "Birds"), put(1, 4, "=B2+0"),
                put(2, 1, "Hill"), put(2, 2, "11"), put(3, 1, site), put(3, 2, "29"),
            ]).unwrap();
            let selected = Area(at(1, 1), at(3, 2));
            commit(vec![Change::Model(if table {
                ModelChange::CreateTable { selected, headers: true, style: None, name: Some("Sightings".into()) }
            } else {
                ModelChange::ToggleAutoFilter { selected }
            })]).unwrap();
            commit(vec![Change::Model(ModelChange::SortRows {
                selected, keys: vec![RowSort { column: 0, descending: false }], header: true,
                case_sensitive: false, orders: vec![vec![site.into(), "Hill".into()]],
            })]).unwrap();
            let read = |h: &SkinHost| {
                let q = query::Cells { interest: Interest::Area(Area(at(2, 1), at(3, 1))) };
                let cells = query::Cells::decode(connect(h).ask(q.request(), BUDGET).unwrap()).unwrap().body.cells;
                let sites = [2, 3].map(|r| cells.iter().find(|c| c.at == at(r, 1)).unwrap().input.clone());
                let first = h.with_session(SelectionCause::Open, |b| calculated(b, CellKey::new(b.host().sheets()[0].id(), 1, 4).unwrap()));
                (sites, first)
            };
            let sorted = ([site.to_owned(), "Hill".to_owned()], 29.);
            let back = reopen_survey(&host);
            for (reopened, h) in [(false, &host), (true, &back)] {
                assert_eq!(read(h), sorted);
                let p = connect(h);
                edits(h, &p)(vec![Change::Model(ModelChange::ReapplyFilter { at: at(1, 1) })]).unwrap();
                let after = read(h);
                assert_eq!(read(&reopen_survey(h)), after);
                let expected = if reopened && site.contains(',') {
                    (["Hill".to_owned(), site.to_owned()], 11.)
                } else {
                    sorted.clone()
                };
                if after != expected { differences.push((table, site, reopened, after)); }
            }
        }
    }
    assert!(differences.is_empty(), "Reapply changed the order: {differences:?}");
}

// Reapply grows the range. Its filter and its sort must agree on where the total is.
#[test]
fn appended_subtotal() {
    use calc_skin::query::Query;
    let connect = |h: &SkinHost| h.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    let mut totals = Vec::new();
    for extend_first in [true, false] {
        let (host, sheet) = blank();
        let port = connect(&host);
        let mut commit = edits(&host, &port);
        let at = |r, c| Key(sheet.0, sheet.1, r, c);
        let put = |r, c, text: &str| Change::Model(ModelChange::Enter { at: at(r, c), text: text.into(), over: false });
        commit(vec![
            put(5, 1, "Site"), put(5, 2, "Birds"), put(6, 1, "Hill"), put(6, 2, "11"),
            put(7, 1, "Hill"), put(7, 2, "29"), put(8, 1, "Pine"), put(8, 2, "13"),
        ]).unwrap();
        let selected = Area(at(5, 1), at(8, 2));
        commit(vec![Change::Model(ModelChange::ToggleAutoFilter { selected })]).unwrap();
        let hill = || Change::Model(ModelChange::SetColumnFilter {
            at: at(5, 1), values: vec!["Hill".into()], blank: false, clear: false,
        });
        commit(vec![hill()]).unwrap();
        commit(vec![Change::Model(ModelChange::SortRows {
            selected, keys: vec![RowSort { column: 1, descending: true }], header: true,
            case_sensitive: false, orders: vec![],
        })]).unwrap();
        commit(vec![put(9, 1, "Total")]).unwrap();
        commit(vec![put(9, 2, "=SUBTOTAL(9,B6:B8)")]).unwrap();
        if extend_first { commit(vec![hill()]).unwrap(); }
        let read = |h: &SkinHost| {
            let q = query::Cells { interest: Interest::Area(Area(at(6, 1), at(9, 1))) };
            let cells = query::Cells::decode(connect(h).ask(q.request(), BUDGET).unwrap()).unwrap().body.cells;
            let row = cells.iter().find(|c| c.input == "Total").unwrap().at.2;
            h.with_session(SelectionCause::Open, |b| {
                let id = b.host().sheets()[0].id();
                let filter = b.host().model().definitions().auto_filter(id).unwrap();
                assert_eq!(filter.filtered_rows.iter().copied().collect::<Vec<_>>(), [8]);
                let key = CellKey::new(id, row, 2).unwrap();
                (filter.area.last().row(), row, b.host().shown_formula(key).unwrap(), calculated(b, key))
            })
        };
        let back = reopen_survey(&host);
        for (reopened, h) in [(false, &host), (true, &back)] {
            let p = connect(h);
            let before = read(h);
            assert_eq!(before, (if extend_first { 9 } else { 8 }, 9, "=SUBTOTAL(9,B6:B8)".into(), 40.));
            edits(h, &p)(vec![Change::Model(ModelChange::ReapplyFilter { at: at(5, 1) })]).unwrap();
            let after = read(h);
            assert_eq!(read(&reopen_survey(h)), after);
            if after != before {
                p.run(Operation::Undo).unwrap();
                while h.advance() {}
                assert_eq!(read(h), before);
                p.run(Operation::Redo).unwrap();
                while h.advance() {}
                assert_eq!(read(h), after);
            }
            totals.push(after);
        }
    }
    assert_eq!(totals, vec![(9, 9, "=SUBTOTAL(9,B6:B8)".into(), 40.); 4]);
}

// A table takes over the original filter range, not rows the filter reached below it.
#[test]
fn saved_filter_range() {
    use calc_skin::query::Query;
    let connect = |h: &SkinHost| h.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    let mut pairs = Vec::new();
    for last in [3, 2] {
        let (host, sheet) = blank();
        let port = connect(&host);
        let mut commit = edits(&host, &port);
        let at = |r, c| Key(sheet.0, sheet.1, r, c);
        let put = |r, c, text: &str| Change::Model(ModelChange::Enter { at: at(r, c), text: text.into(), over: false });
        commit(vec![
            put(1, 1, "Site"), put(1, 2, "Birds"), put(1, 4, "=SUBTOTAL(109,B2:B3)"),
            put(2, 1, "Hill"), put(2, 2, "11"), put(3, 1, "Pine"), put(3, 2, "29"),
        ]).unwrap();
        let range = |r| Area(at(1, 1), at(r, 2));
        commit(vec![Change::Model(ModelChange::ToggleAutoFilter { selected: range(last) })]).unwrap();
        let read = |h: &SkinHost| {
            let p = connect(h);
            let q = query::ColumnEntries { at: at(1, 1), use_validation: true };
            let choices = query::ColumnEntries::decode(p.ask(q.request(), BUDGET).unwrap()).unwrap().body.filter.unwrap();
            let rows = query::Geometry::decode(p.ask(query::Geometry { sheet }.request(), BUDGET).unwrap()).unwrap().body.rows;
            let hidden = rows.into_iter().filter(|row| row.2).map(|row| row.0).collect::<Vec<_>>();
            let subtotal = h.with_session(SelectionCause::Open, |b| calculated(b, CellKey::new(b.host().sheets()[0].id(), 1, 4).unwrap()));
            (choices.values, hidden, subtotal)
        };
        let both = (vec![("Hill".into(), true), ("Pine".into(), true)], vec![], 40.);
        let hill = (vec![("Hill".into(), true), ("Pine".into(), false)], vec![3], 11.);
        assert_eq!(read(&host), both);
        commit(vec![Change::Model(ModelChange::SetColumnFilter {
            at: at(1, 1), values: vec!["Hill".into()], blank: false, clear: false,
        })]).unwrap();
        let back = reopen_survey(&host);
        let pair = [&host, &back].map(|h| {
            assert_eq!(read(h), hill);
            let p = connect(h);
            edits(h, &p)(vec![Change::Model(ModelChange::CreateTable {
                selected: range(3), headers: true, style: None, name: None,
            })]).unwrap();
            let table = read(h);
            assert_eq!(read(&reopen_survey(h)), table);
            p.run(Operation::Undo).unwrap();
            while h.advance() {}
            assert_eq!(read(h), hill);
            p.run(Operation::Redo).unwrap();
            while h.advance() {}
            assert_eq!(read(h), table);
            table
        });
        assert_eq!(pair[0], if last == 3 { hill } else { both });
        pairs.push(pair);
    }
    for [live, reopened] in pairs { assert_eq!(live, reopened); }
}

// A fill offered by the arrow must work on the same rows as its list of values.
#[test]
fn filter_extra_color() {
    use calc_skin::query::Query;
    let (host, sheet) = blank();
    let port = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    let mut commit = edits(&host, &port);
    let at = |r| Key(sheet.0, sheet.1, r, 1);
    let put = |at, text: &str| Change::Model(ModelChange::Enter { at, text: text.into(), over: false });
    commit(vec![
        put(at(1), "Birds"), put(at(2), "11"), put(at(3), "29"),
        put(Key(sheet.0, sheet.1, 1, 3), "=SUBTOTAL(109,A2:A3)"),
    ]).unwrap();
    commit(vec![Change::Model(ModelChange::FormatCells {
        areas: vec![Area(at(3), at(3))],
        format: Box::new(CellFormatting { fill_color: Some(FormatColor::Rgb([255, 199, 206])), ..Default::default() }),
    })]).unwrap();
    commit(vec![Change::Model(ModelChange::ToggleAutoFilter { selected: Area(at(1), at(2)) })]).unwrap();
    let pink = || {
        let q = query::ColumnEntries { at: at(1), use_validation: true };
        let menu = query::ColumnEntries::decode(port.ask(q.request(), BUDGET).unwrap()).unwrap().body.filter.unwrap();
        assert_eq!(menu.values, [("11".into(), true), ("29".into(), true)]);
        assert_eq!(menu.fills.len(), 2);
        let sample = menu.fills.iter().find(|item| item.color.as_deref() == Some("#ffc7ce")).unwrap();
        assert_eq!(sample.at, at(3));
        Change::Model(ModelChange::FilterByCell { at: sample.at, by: CellFilter::Fill })
    };
    let subtotal = || host.with_session(SelectionCause::Open, |b| calculated(b, CellKey::new(b.host().sheets()[0].id(), 1, 3).unwrap()));
    assert_eq!(subtotal(), 40.);
    let first = commit(vec![pink()]);
    let got = subtotal();
    if first.is_ok() {
        port.run(Operation::Undo).unwrap();
        while host.advance() {}
    }
    assert_eq!(subtotal(), 40.);
    commit(vec![Change::Model(ModelChange::SetColumnFilter {
        at: at(1), values: vec!["29".into()], blank: false, clear: false,
    })]).unwrap();
    assert_eq!(subtotal(), 29.);
    commit(vec![Change::Model(ModelChange::ClearFilter { at: at(1) })]).unwrap();
    assert_eq!(subtotal(), 40.);
    commit(vec![pink()]).unwrap();
    assert_eq!(subtotal(), 29.);
    first.unwrap();
    assert_eq!(got, subtotal());
}

// Sort by Color from a filter arrow must keep the heading above the data.
#[test]
fn color_sort_heading() {
    use calc_skin::query::Query;
    let connect = |h: &SkinHost| h.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    let results = [3, 2].map(|end| {
        let (host, sheet) = blank();
        let port = connect(&host);
        let mut commit = edits(&host, &port);
        let at = |r| Key(sheet.0, sheet.1, r, 1);
        let put = |at, text: &str| Change::Model(ModelChange::Enter { at, text: text.into(), over: false });
        commit(vec![
            put(at(1), "Bird"), put(at(2), "Wren"), put(at(3), "Owl"),
            put(Key(sheet.0, sheet.1, 1, 3), "=COUNTIF(A2:A3,\"Owl\")"),
        ]).unwrap();
        commit(vec![Change::Model(ModelChange::FormatCells {
            areas: vec![Area(at(3), at(3))],
            format: Box::new(CellFormatting { fill_color: Some(FormatColor::Rgb([255, 199, 206])), ..Default::default() }),
        })]).unwrap();
        commit(vec![Change::Model(ModelChange::ToggleAutoFilter { selected: Area(at(1), at(end)) })]).unwrap();
        let q = query::ColumnEntries { at: at(1), use_validation: true };
        let menu = query::ColumnEntries::decode(port.ask(q.request(), BUDGET).unwrap()).unwrap().body.filter.unwrap();
        let pink = menu.fills.iter().find(|item| item.color.as_deref() == Some("#ffc7ce")).unwrap().at;
        assert_eq!(pink, at(3));
        let read = |h: &SkinHost| {
            let q = query::Cells { interest: Interest::Area(Area(at(1), at(3))) };
            let cells = query::Cells::decode(connect(h).ask(q.request(), BUDGET).unwrap()).unwrap().body.cells;
            let birds = [1, 2, 3].map(|r| cells.iter().find(|cell| cell.at == at(r)).unwrap().input.clone());
            let count = h.with_session(SelectionCause::Open, |b| calculated(b, CellKey::new(b.host().sheets()[0].id(), 1, 3).unwrap()));
            (birds, count)
        };
        let before = read(&host);
        assert_eq!(before, (["Bird", "Wren", "Owl"].map(str::to_owned), 1.));
        commit(vec![Change::Model(ModelChange::SortOnTop { selected: Area(pink, pink), at: pink, by: CellFilter::Fill })]).unwrap();
        let sorted = read(&host);
        port.run(Operation::Undo).unwrap();
        while host.advance() {}
        assert_eq!(read(&host), before);
        port.run(Operation::Redo).unwrap();
        while host.advance() {}
        assert_eq!(read(&host), sorted);
        assert_eq!(read(&reopen_survey(&host)), sorted);
        sorted
    });
    assert_eq!(results[0], (["Bird", "Owl", "Wren"].map(str::to_owned), 1.));
    assert_eq!(results[1], results[0]);
}

// Copying a fill onto a number must not leave its reader calculating in an idle workbook.
#[test]
fn pasted_fill_result() {
    use calc_skin::query::Query;
    let results = [false, true].map(|paste| {
        let (host, s) = blank();
        let port = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
        let mut commit = edits(&host, &port);
        let (a, b) = (Key(s.0, s.1, 1, 1), Key(s.0, s.1, 1, 2));
        let pink = [255, 199, 206];
        let fill = |at| Change::Model(ModelChange::FormatCells {
            areas: vec![Area(at, at)],
            format: Box::new(CellFormatting { fill_color: Some(FormatColor::Rgb(pink)), ..Default::default() }),
        });
        commit(vec![
            Change::Model(ModelChange::Enter { at: a, text: "7".into(), over: false }),
            Change::Model(ModelChange::Enter { at: b, text: "=A1+5".into(), over: false }),
        ]).unwrap();
        commit(vec![fill(b)]).unwrap();
        let read = |colored| {
            let q = query::Cells { interest: Interest::Area(Area(a, b)) };
            let cells = query::Cells::decode(port.ask(q.request(), BUDGET).unwrap()).unwrap().body.cells;
            let first = cells.iter().find(|c| c.at == a).unwrap();
            let sum = cells.iter().find(|c| c.at == b).unwrap();
            assert_eq!(first.shown.value.display(), "7");
            assert_eq!(first.solid_fill, if colored { Some(pink) } else { None });
            assert_eq!(sum.solid_fill, Some(pink));
            assert_eq!(sum.shown.value.display(), "12");
            host.with_session(SelectionCause::Open, |book| {
                assert_eq!(book.host().calc_mode(), calc_host::CalcMode::Automatic);
                assert_eq!(book.host().calculation_state(), 0);
                assert!(!book.has_unfinished_calculation());
            });
            sum.shown.provenance.clone()
        };
        assert!(matches!(read(false), Provenance::Calculated { .. }));
        if paste {
            let workbook = port.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp.workbook;
            port.run(Operation::CopyCells { workbook, copy: 1, from: Area(b, b) }).unwrap();
            commit(vec![Change::Model(ModelChange::PasteCopied {
                copy: 1, to: Area(a, a),
                contents: PasteContents::Special {
                    part: PastePart::Formats, transpose: false, skip_blanks: false, arithmetic: None,
                },
            })]).unwrap();
        } else {
            commit(vec![fill(a)]).unwrap();
        }
        let saved = || {
            let mut bytes = Vec::new();
            host.with_session(SelectionCause::Open, |book| book.save(&Default::default(), &mut bytes).unwrap());
            let mut back = HostSession::open(Arc::new(MemorySource::new(bytes)), &Default::default(), Default::default()).unwrap();
            let sum = CellKey::new(back.host().sheets()[0].id(), 1, 2).unwrap();
            let page = calc_host::project(back.host(), &calc_host::ProjectionRequest { cells: vec![sum] }).unwrap();
            let before_calculation = page.cells()[0].value().shown().and_then(|v| v.as_number());
            assert!(back.dispatch(calc_host::SkinIntent::Rebuild).accepted());
            while back.has_pending_calculation() { back.advance_calculation(); }
            assert_eq!(calculated(&back, sum), 12.);
            before_calculation
        };
        let status = read(true);
        let cached = saved();
        port.run(Operation::Calculate { scope: SourceRef::Workbook }).unwrap();
        while host.advance() {}
        assert!(matches!(read(true), Provenance::Calculated { .. }));
        assert_eq!(saved(), Some(12.));
        (matches!(status, Provenance::Calculated { .. }), cached)
    });
    assert_eq!(results[0], (true, Some(12.)));
    assert_eq!(results[1], results[0]);
}

// B1 always contains zero. Leaving it out of the sum must not turn a square into a line.
#[test]
fn solver_spill_maximum() {
    use calc_host::{SolverAim, SolverConstraint, SolverEnd, SolverMethod, SolverMust, SolverRelation, SolverRight, SolverSetUp};
    let answers = ["=SUM(B1:B3)-A1", "=SUM(B2:B3)-A1"].map(|formula| {
        let mut book = HostSession::open(
            Arc::new(MemorySource::new(blank_package())), &Default::default(), Default::default(),
        ).unwrap();
        let sheet = book.host().sheets()[0].id();
        let cell = |col| CellKey::new(sheet, 1, col).unwrap();
        let (input, output) = (cell(1), cell(3));
        enter(&mut book, input, "0");
        enter(&mut book, cell(2), "=SEQUENCE(A1+1,1,0,2)");
        enter(&mut book, output, formula);
        let scores = ["0", "1", "2"].map(|count| {
            enter(&mut book, input, count);
            assert_eq!(calculated(&book, cell(2)), 0.);
            calculated(&book, output)
        });
        assert_eq!(scores, [0., 1., 4.]);
        let model = SolverSetUp {
            sheet, changing: vec![input], objective: Some((output, SolverAim::Maximize)),
            method: SolverMethod::Linear, not_negative: true, precision: 1e-6, seconds: None,
            constraints: vec![
                SolverConstraint { left: vec![input], must: SolverMust::BeWhole },
                SolverConstraint {
                    left: vec![input],
                    must: SolverMust::Compare(SolverRelation::AtMost, SolverRight::Number(2.)),
                },
            ],
        };
        let answer = book.host().solve(&model, &mut || true).unwrap();
        assert_eq!(calculated(&book, output), 4.);
        (answer.end, SolverEnd::NotLinear(output))
    });
    for (got, expected) in answers {
        assert_eq!(got, expected);
    }
}

// Paste the format before entering the formula. A1 still holds 12.25 and B1 calculates 49.
fn four_lengths() -> (SkinHost, Key, Key) {
    let (host, s) = blank();
    host.with_session(SelectionCause::Open, |book| {
        assert!(book.dispatch(calc_host::SkinIntent::SetDisplayedPrecision).accepted());
    });
    while host.advance() {}
    let [a, b] = [1, 2].map(|c| Key(s.0, s.1, 1, c));
    let port = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    let mut edit = edits(&host, &port);
    edit(vec![Change::Model(ModelChange::Enter { at: a, text: "12.25".into(), over: false })]).unwrap();
    edit(vec![Change::Model(ModelChange::FormatCells {
        areas: vec![Area(b, b)],
        format: Box::new(CellFormatting { number_format: Some("0".into()), ..Default::default() }),
    })]).unwrap();
    let workbook = port.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp.workbook;
    port.run(Operation::CopyCells { workbook, copy: 1, from: Area(b, b) }).unwrap();
    edit(vec![Change::Model(ModelChange::PasteCopied {
        copy: 1, to: Area(a, a),
        contents: PasteContents::Special {
            part: PastePart::Formats, transpose: false, skip_blanks: false, arithmetic: None,
        },
    })]).unwrap();
    edit(vec![Change::Model(ModelChange::Enter { at: b, text: "=A1*4".into(), over: false })]).unwrap();
    drop(edit);
    (host, a, b)
}

fn length_sum(host: &SkinHost) -> f64 {
    host.with_session(SelectionCause::Open, |book| {
        let sheet = book.host().sheets()[0].id();
        assert!(book.host().precision_as_displayed());
        assert_eq!(book.host().number_format(CellKey::new(sheet, 1, 1).unwrap()), Some("0"));
        calculated(book, CellKey::new(sheet, 1, 2).unwrap())
    })
}

#[test]
fn seek_length() {
    let answers = [false, true].map(|seek| {
        let (host, a, b) = four_lengths();
        assert_eq!(length_sum(&host), 49.);
        let port = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
        let change = if seek {
            ModelChange::GoalSeek { target: b, goal: "48".into(), changing: a, found: None }
        } else {
            ModelChange::Enter { at: a, text: "12.25".into(), over: false }
        };
        edits(&host, &port)(vec![Change::Model(change)]).unwrap();
        let answer = (length_sum(&host), length_sum(&reopen_survey(&host)));
        answer
    });
    assert_eq!(answers[0], (48., 48.));
    assert_eq!(answers[1], answers[0]);
}

#[test]
fn undo_length() {
    let answers = [true, false].map(|column| {
        let (host, a, _) = four_lengths();
        assert_eq!(length_sum(&host), 49.);
        let port = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
        let change = if column {
            ModelChange::DeleteCells { selected: Area(a, a), shift: DeleteShift::EntireColumn }
        } else {
            ModelChange::ClearContents { areas: vec![Area(a, a)] }
        };
        edits(&host, &port)(vec![Change::Model(change)]).unwrap();
        if column {
            host.with_session(SelectionCause::Open, |book| {
                let cell = CellKey::new(book.host().sheets()[0].id(), 1, 1).unwrap();
                assert!(book.host().shown_formula(cell).unwrap().contains("#REF!"));
            });
        } else {
            assert_eq!(length_sum(&host), 0.);
        }
        port.run(Operation::Undo).unwrap();
        while host.advance() {}
        let result = (length_sum(&host), length_sum(&reopen_survey(&host)));
        result
    });
    assert_eq!(answers[0], (49., 49.));
    assert_eq!(answers[1], answers[0]);
}

// Before the first calculation the file supplies the displayed numbers and their spill range.
#[test]
fn saved_spill_range() {
    use calc_skin::query::Query;
    let (book, sheet) = blank();
    let connect = |h: &SkinHost| h.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    let put = |at, text: &str| Change::Model(ModelChange::Enter { at, text: text.into(), over: false });
    let port = connect(&book);
    edits(&book, &port)(vec![put(Key(sheet.0, sheet.1, 2, 2), "=SEQUENCE(2,1,13,7)")]).unwrap();
    port.run(Operation::SetCalculation(CalculationMode::Manual)).unwrap();
    while book.advance() {}
    let mut bytes = Vec::new();
    book.with_session(SelectionCause::Open, |b| b.save_copy(&Default::default(), &mut bytes).unwrap());
    let [window] = open_books([("Birds.xlsx", bytes)]);
    let host = window.host();
    let port = connect(host);
    let sheet = host.with_session(SelectionCause::Open, |b| Sheet::of(b.host().sheets()[0].id()));
    let at = |r, c| Key(sheet.0, sheet.1, r, c);
    let area = Area(at(2, 2), at(3, 2));
    let marked = || {
        let question = query::Cells { interest: Interest::Area(area) };
        let page = query::Cells::decode(port.ask(question.request(), BUDGET).unwrap()).unwrap().body;
        host.with_session(SelectionCause::Open, |b| {
            assert_eq!(b.host().calc_mode(), calc_host::CalcMode::Manual);
            let anchor = CellKey::new(b.host().sheets()[0].id(), 2, 2).unwrap();
            assert_eq!(b.host().spill_area(anchor).map(Area::of), Some(area));
        });
        [2, 3].map(|row| {
            let cell = page.cells.iter().find(|c| c.at == at(row, 2)).unwrap();
            assert_eq!(cell.shown.value.display(), if row == 2 { "13" } else { "20" });
            cell.spill == Some(SpillExtent::Filled(area))
        })
    };
    assert_eq!(marked(), [true; 2]);
    edits(host, &port)(vec![put(at(1, 6), "97")]).unwrap();
    let edited = marked();
    port.run(Operation::Undo).unwrap();
    while host.advance() {}
    let undone = marked();
    port.run(Operation::Calculate { scope: SourceRef::Workbook }).unwrap();
    while host.advance() {}
    assert_eq!(marked(), [true; 2]);
    assert_eq!([edited, undone], [[true; 2]; 2]);
}

/// A number that no cell holds while displayed precision is turned on comes back rounded, as the others are.
#[test]
fn an_undo_after_displayed_precision_came_on_rounds() {
    let (host, s) = blank();
    let port = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    let mut edit = edits(&host, &port);
    let [a, b] = [1, 2].map(|c| Key(s.0, s.1, 1, c));
    let put = |at, text: &str| Change::Model(ModelChange::Enter { at, text: text.into(), over: false });
    edit(vec![put(a, "12.25"), put(b, "=A1*4")]).unwrap();
    edit(vec![Change::Model(ModelChange::FormatCells {
        areas: vec![Area(a, a)],
        format: Box::new(CellFormatting { number_format: Some("0".into()), ..Default::default() }),
    })]).unwrap();
    edit(vec![Change::Model(ModelChange::ClearContents { areas: vec![Area(a, a)] })]).unwrap();
    host.with_session(SelectionCause::Open, |book| {
        assert!(book.dispatch(calc_host::SkinIntent::SetDisplayedPrecision).accepted());
    });
    while host.advance() {}
    port.run(Operation::Undo).unwrap();
    while host.advance() {}
    assert_eq!(length_sum(&host), 48.);
}

/// A sum beside an array that something stands in the way of stays a line for the Solver.
#[test]
fn an_array_that_cannot_reach_a_sum_bends_nothing() {
    use calc_host::{SolverAim, SolverConstraint, SolverEnd, SolverMethod, SolverMust, SolverRelation, SolverRight, SolverSetUp};
    let mut book = HostSession::open(Arc::new(MemorySource::new(blank_package())), &Default::default(), Default::default()).unwrap();
    let sheet = book.host().sheets()[0].id();
    let cell = |row, col| CellKey::new(sheet, row, col).unwrap();
    for (row, col, text) in [(1, 1, "0"), (1, 2, "=SEQUENCE(1,1,A1,2)"), (2, 2, "5"), (1, 3, "=SUM(B2:B3)+2*A1")] {
        enter(&mut book, cell(row, col), text);
    }
    let model = SolverSetUp {
        sheet, changing: vec![cell(1, 1)], objective: Some((cell(1, 3), SolverAim::Maximize)),
        method: SolverMethod::Linear, not_negative: true, precision: 1e-6, seconds: None,
        constraints: vec![SolverConstraint {
            left: vec![cell(1, 1)],
            must: SolverMust::Compare(SolverRelation::AtMost, SolverRight::Number(2.)),
        }],
    };
    let answer = book.host().solve(&model, &mut || true).unwrap();
    assert!(!matches!(answer.end, SolverEnd::NotLinear(_)), "{:?}", answer.end);
}

/// A workbook that Excel 16.0.20729 saved: a filter on A1:B2 took in row 3, and hides it. A table over the three rows has
/// no condition then, and both rows show.
#[test]
fn a_file_of_excel_says_which_range_its_filter_was_given() {
    let file = include_bytes!("fixtures/filter-with-a-row-taken-in.xlsx").to_vec();
    let host = SkinHost::new(HostSession::open(Arc::new(MemorySource::new(file)), &Default::default(), Default::default()).unwrap());
    let sheet = host.with_session(SelectionCause::Open, |b| Sheet::of(b.host().sheets()[0].id()));
    let port = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    let hidden = || {
        use calc_skin::query::Query;
        let rows = query::Geometry::decode(port.ask(query::Geometry { sheet }.request(), BUDGET).unwrap()).unwrap().body.rows;
        rows.into_iter().filter(|row| row.2).map(|row| row.0).collect::<Vec<_>>()
    };
    assert_eq!(hidden(), [3]);
    let selected = Area(Key(sheet.0, sheet.1, 1, 1), Key(sheet.0, sheet.1, 3, 2));
    edits(&host, &port)(vec![Change::Model(ModelChange::CreateTable { selected, headers: true, style: None, name: None })]).unwrap();
    assert_eq!(hidden(), [0; 0]);
}
