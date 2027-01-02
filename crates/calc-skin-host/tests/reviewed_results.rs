//! What the reviewer of docs/reviews/codex found on 1 January 2027, with the reviewer's own cases: saved-site-order.md,
//! appended-subtotal.md, saved-filter-range.md, filter-extra-color.md, color-sort-heading.md, pasted-fill-result.md,
//! solver-spill-maximum.md, seek-length.md, undo-length.md and saved-spill-range.md.
//! And of 2 January, among them let-workbook-name.md, formula-bar-text.md, table-scope.md, copied-table-address.md,
//! saving-birds.md, filter-blank.md, resized-count.md, total-heading.md, saved-file-name.md and paired-headings.md.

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

// The cases of linked-trial.md, matching-averages.md, saved-site-code.md, fill-spilled-count.md, switched-error-length.md,
// cut-named-offset.md, shortcut-time.md, shortcut-date.md, current-array-counts.md, region-counts.md,
// chart-spilled-counts.md, saved-chart-counts.md and shifted-bird-count.md.

// Reapplying the last sort without editing either row should leave the first sighting first.
// Test a custom list on both a table and a range with filter arrows.
fn reapply_sites(sites: &[&str]) {
    use calc_skin::query::Query;
    let connect = |h: &SkinHost| h.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    let mut differences = Vec::new();
    for table in [true, false] {
        for &site in sites {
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
                println!("table={table} reopened={reopened} sorted={sorted:?} reapplied={after:?}");
                assert_eq!(read(&reopen_survey(h)), after);
                if after != sorted { differences.push((table, site, reopened, after)); }
            }
        }
    }
    assert!(differences.is_empty(), "Reapply changed the order: {differences:?}");
}

// Only G reads the first table. H substitutes the same 11 the formula already uses.
fn check_linked_trial(named: bool) {
    let results = ["only", "both", "reverse", "undo"].map(|route| {
        let (host, sheet) = blank();
        let port = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
        let at = |r, c| Key(sheet.0, sheet.1, r, c);
        let put = |r, c, text: &str| Change::Model(ModelChange::Enter { at: at(r, c), text: text.into(), over: false });
        let mut edit = edits(&host, &port);
        if named { edit(vec![trial_name(false)]).unwrap(); }
        edit(vec![
            put(1, 1, "7"), put(2, 1, "11"), put(3, 1, "17"), put(4, 1, "19"),
            put(1, 4, "=A1+A3"), put(2, 3, "5"),
            put(1, 7, "=D2+A2"), put(1, 8, if named { "=A2+Birds" } else { "=A2+A4" }), put(2, 6, "11"),
        ]).unwrap();
        for (left, right, input) in [(3, 4, 1), (6, 8, 2)] {
            edit(vec![Change::Model(ModelChange::DataTable {
                area: Area(at(1, left), at(2, right)), row_input: None, column_input: Some(at(input, 1)),
            })]).unwrap();
        }
        let read = |h: &SkinHost| h.with_session(SelectionCause::Open, |book| {
            let s = book.host().sheets()[0].id();
            [(2, 4), (2, 7), (1, 8), (2, 8)].map(|(r, c)| calculated(book, CellKey::new(s, r, c).unwrap()))
        });
        let run = |op| { port.run(op).unwrap(); while host.advance() {} };
        run(Operation::SetCalculation(CalculationMode::Manual));
        assert_eq!(read(&host), [22., 33., 30., 30.]);
        if matches!(route, "both" | "undo") { edit(vec![put(3, 1, "29")]).unwrap(); }
        if route == "undo" { run(Operation::Undo); }
        edit(vec![if named { trial_name(true) } else { put(4, 1, "47") }]).unwrap();
        if route == "reverse" { edit(vec![put(3, 1, "29")]).unwrap(); }
        run(Operation::Calculate { scope: SourceRef::Workbook });
        let first = read(&host);
        let workbook = port.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp.workbook;
        let h2 = at(2, 8);
        run(Operation::CopyCells { workbook, copy: 1, from: Area(h2, h2) });
        edit(vec![Change::Model(ModelChange::PasteCopied {
            copy: 1, to: Area(at(2, 10), at(2, 10)), contents: PasteContents::Values,
        })]).unwrap();
        let back = reopen_survey(&host);
        let d2 = if matches!(route, "both" | "reverse") { 34. } else { 22. };
        assert_eq!(read(&back), [d2, d2 + 11., 58., 58.]);
        let copied = back.with_session(SelectionCause::Open, |book| {
            let j2 = CellKey::new(book.host().sheets()[0].id(), 2, 10).unwrap();
            book.host().model().cell(j2).cloned()
        });
        println!("{route}: D2 G2 H1 H2 after Calculate: {first:?}, reopened J2: {copied:?}");
        assert_eq!(first[0], d2);
        if d2 == 22. { assert_eq!(first[1], 33.); }
        ([first[2], first[3]], copied)
    });
    assert_eq!(results[0], ([58., 58.], calc_host::interpret_entry("58").unwrap()));
    for result in &results[1..] { assert_eq!(*result, results[0]); }
}

#[test]
fn linked_trial_after_undo() {
    check_linked_trial(false);
}

fn trial_name(replace: bool) -> Change {
    let name = "Birds".into();
    let change = if replace {
        NameChange::SetFormula { name, formula: "=47".into(), comment: None }
    } else {
        NameChange::Define { name, formula: "=19".into(), comment: None }
    };
    Change::Model(ModelChange::Name { scope: NameScope::Workbook, change })
}

#[test]
fn linked_trial_name() {
    check_linked_trial(true);
}

// Choose Average from the Total Row list for two identical columns, as Classic does.
#[test]
fn matching_averages() {
    use calc_skin::query::Query;
    let (host, sheet) = blank();
    host.with_session(SelectionCause::Open, |book| {
        assert!(book.dispatch(calc_host::SkinIntent::SetDisplayedPrecision).accepted());
    });
    while host.advance() {}
    let port = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    let mut edit = edits(&host, &port);
    let at = |r, c| Key(sheet.0, sheet.1, r, c);
    let put = |r, c, text: &str| Change::Model(ModelChange::Enter { at: at(r, c), text: text.into(), over: false });
    edit(vec![
        put(1, 1, "North"), put(1, 2, "South"), put(2, 1, "11"), put(2, 2, "11"), put(3, 1, "14"), put(3, 2, "14"),
    ]).unwrap();
    edit(vec![Change::Model(ModelChange::CreateTable {
        selected: Area(at(1, 1), at(3, 2)), headers: true, style: None, name: Some("Birds".into()),
    })]).unwrap();
    edit(vec![Change::Model(ModelChange::FormatCells {
        areas: vec![Area(at(2, 1), at(3, 2))],
        format: Box::new(CellFormatting { number_format: Some("0".into()), ..Default::default() }),
    })]).unwrap();
    edit(vec![Change::Model(ModelChange::ChangeTable {
        at: at(2, 1), change: TableEdit::Set { option: TableOption::TotalRow, on: true },
    })]).unwrap();
    for c in [1, 2] {
        let q = query::ColumnEntries { at: at(4, c), use_validation: true };
        let choices = || query::ColumnEntries::decode(port.ask(q.request(), BUDGET).unwrap()).unwrap().body.totals.unwrap();
        let menu = choices();
        let i = menu.functions.iter().position(|(name, _)| name == "Average").unwrap();
        edit(vec![put(4, c, &menu.functions[i].1)]).unwrap();
        assert_eq!(choices().chosen, Some(i as u32));
    }
    edit(vec![put(1, 4, "=A4=B4")]).unwrap();
    let read = |h: &SkinHost| h.with_session(SelectionCause::Open, |book| {
        assert!(book.host().precision_as_displayed());
        let key = |r, c| CellKey::new(book.host().sheets()[0].id(), r, c).unwrap();
        let formats = [1, 2].map(|c| book.host().number_format(key(4, c)).unwrap_or("General").to_owned());
        let averages = [1, 2].map(|c| calculated(book, key(4, c)));
        let page = calc_host::project(book.host(), &calc_host::ProjectionRequest { cells: vec![key(1, 4)] }).unwrap();
        let equal = page.cells()[0].value();
        assert!(matches!(equal, calc_host::ProjectedValue::Calculated { .. }));
        (formats, averages, equal.shown().unwrap().as_logical().unwrap())
    });
    let live = read(&host);
    let back = read(&reopen_survey(&host));
    println!("A4 and B4 formats, averages and equality: live {live:?}, reopened {back:?}");
    assert_eq!(back, live);
    assert_eq!(live, (["0".to_owned(), "0".to_owned()], [13., 13.], true));
}


#[test]
fn saved_site_code() {
    reapply_sites(&["Plot_X2025_North", "Plot_x2025_North"]);
}

#[test]
fn fill_spilled_count() {
    let fill = |spill, ctrl| {
        let (host, s) = blank();
        let port = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
        let mut commit = edits(&host, &port);
        let at = |r, c| Key(s.0, s.1, r, c);
        let put = |r, c, text: &str| Change::Model(ModelChange::Enter {
            at: at(r, c), text: text.into(), over: false,
        });
        commit(vec![
            if spill { put(1, 1, "=SEQUENCE(1,2,11,18)") } else { put(1, 2, "29") },
            put(2, 2, "11"), put(3, 2, "97"), put(1, 4, "=SUM(B3:B4)"),
        ]).unwrap();
        let read = |h: &SkinHost| h.with_session(SelectionCause::Open, |book| {
            let id = book.host().sheets()[0].id();
            let cells = (1..=4).map(|r| CellKey::new(id, r, 2).unwrap()).collect();
            let page = calc_host::project(book.host(), &calc_host::ProjectionRequest { cells }).unwrap();
            let counts = page.cells().iter().map(|c| c.value().shown().and_then(|v| v.as_number())).collect::<Vec<_>>();
            assert_eq!(counts[..2], [Some(29.), Some(11.)]);
            assert_eq!(page.cells()[0].spill().is_some(), spill);
            (counts[2], counts[3], calculated(book, CellKey::new(id, 1, 4).unwrap()))
        });
        let before = (Some(97.), None, 97.);
        assert_eq!(read(&host), before);
        let from = Area(at(1, 2), at(2, 2));
        let to = Area(at(3, 2), at(4, 2));
        commit(vec![Change::Model(if ctrl {
            ModelChange::ExtendFill { from, to, invert_series: true, lists: vec![] }
        } else {
            ModelChange::ExtendFillWithChoice { from, to, choice: FillHandleChoice::Copy, lists: vec![] }
        })]).unwrap();
        let result = read(&host);
        port.run(Operation::Undo).unwrap();
        while host.advance() {}
        assert_eq!(read(&host), before);
        port.run(Operation::Redo).unwrap();
        while host.advance() {}
        assert_eq!(read(&host), result);
        assert_eq!(read(&reopen_survey(&host)), result);
        println!("spill={spill} Ctrl={ctrl}, B3 B4 and D1 after reopening: {result:?}");
        result
    };
    let expected = (Some(29.), Some(11.), 40.);
    assert_eq!(fill(false, false), expected);
    assert_eq!(fill(false, true), expected);
    assert_eq!(fill(true, false), expected);
    assert_eq!(fill(true, true), expected);
}

#[test]
fn switched_error_length() {
    let results = [false, true].map(|full| {
        let (host, s) = blank();
        let port = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
        let mut edit = edits(&host, &port);
        let at = |c| Key(s.0, s.1, 1, c);
        let put = |c, text: &str| Change::Model(ModelChange::Enter {
            at: at(c), text: text.into(), over: false,
        });
        edit(vec![
            put(1, "0"), put(2, "=IF(A1,REGEXEXTRACT(\"Owl\",\"[0-9]+\"),NA())"),
            put(3, "=LEN(VALUETOTEXT(B1,1))"),
        ]).unwrap();
        let length = |h: &SkinHost| h.with_session(SelectionCause::Open, |book| {
            assert!(!book.has_unfinished_calculation());
            calculated(book, CellKey::new(book.host().sheets()[0].id(), 1, 3).unwrap())
        });
        assert_eq!(length(&host), 4.);
        edit(vec![put(1, "1")]).unwrap();
        if full {
            port.run(Operation::CalculateFull).unwrap();
            while host.advance() {}
        }
        let live = length(&host);
        let workbook = port.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp.workbook;
        port.run(Operation::CopyCells { workbook, copy: 1, from: Area(at(3), at(3)) }).unwrap();
        edit(vec![Change::Model(ModelChange::PasteCopied {
            copy: 1, to: Area(at(4), at(4)),
            contents: PasteContents::Special { part: PastePart::Values, transpose: false, skip_blanks: false, arithmetic: None },
        })]).unwrap();
        let back = reopen_survey(&host);
        let copy = back.with_session(SelectionCause::Open, |book| {
            let cell = CellKey::new(book.host().sheets()[0].id(), 1, 4).unwrap();
            let page = calc_host::project(book.host(), &calc_host::ProjectionRequest { cells: vec![cell] }).unwrap();
            let calc_host::ProjectedValue::Literal(value) = page.cells()[0].value() else { panic!("Expected a number in D1") };
            value.as_number().unwrap()
        });
        assert_eq!(copy, live);
        (live, length(&back), copy)
    });
    println!("Length before copying, reopened formula and copy, without and with full calculation: {results:?}");
    assert_eq!(results[1], (6., 6., 6.));
    assert_eq!(results[0], results[1]);
}

// The cut adds Sheet1! to the inner name. Neither the offsets nor the calling row move.
#[test]
fn cut_named_offset() {
    let mut results = Vec::new();
    for offsets in ["@StepsHere", "Sheet1!StepsHere", "StepsHere"] {
        let (host, sheet) = blank();
        let port = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
        let mut edit = edits(&host, &port);
        edit(vec![Change::Model(ModelChange::InsertWorksheetAfter { after: sheet })]).unwrap();
        let other = host.with_session(SelectionCause::Open, |b| Sheet::of(b.host().sheets()[1].id()));
        let put = |r, c, text: &str| Change::Model(ModelChange::Enter {
            at: Key(sheet.0, sheet.1, r, c), text: text.into(), over: false,
        });
        edit(vec![put(1, 1, "0"), put(2, 1, "1"), put(1, 2, "11"), put(2, 2, "29"), put(3, 2, "53")]).unwrap();
        let define = |name: &str, formula: &str| Change::Model(ModelChange::Name {
            scope: NameScope::Sheet(sheet),
            change: NameChange::Define { name: name.into(), formula: formula.into(), comment: None },
        });
        edit(vec![define("StepsHere", "=Sheet1!$A$1:$A$2")]).unwrap();
        edit(vec![define("BirdArea", &format!("=OFFSET(Sheet1!$B$1,{offsets},0,2)"))]).unwrap();
        edit(vec![put(2, 4, "=SUM(BirdArea)"), put(2, 5, "=SUM(BirdArea)")]).unwrap();
        let pair = |h: &SkinHost, moved: bool| h.with_session(SelectionCause::Open, |b| {
            assert!(!b.has_unfinished_calculation());
            [(0, 5), (usize::from(moved), 4)].map(|(i, c)| {
                let cell = CellKey::new(b.host().sheets()[i].id(), 2, c).unwrap();
                assert_eq!(b.host().shown_formula(cell).as_deref(), Some("=SUM(BirdArea)"));
                calculated(b, cell)
            })
        });
        let before = pair(&host, false);
        assert_eq!(before[0], before[1]);
        let d2 = |s: Sheet| Key(s.0, s.1, 2, 4);
        let from = Area(d2(sheet), d2(sheet));
        let to = Area(d2(other), d2(other));
        let workbook = port.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp.workbook;
        port.run(Operation::CutCells { workbook, copy: 1, from }).unwrap();
        edit(vec![Change::Model(ModelChange::MoveRange { from, to, alert_before_overwriting: true })]).unwrap();
        let after = pair(&host, true);
        port.run(Operation::Undo).unwrap();
        while host.advance() {}
        assert_eq!(pair(&host, false), before);
        port.run(Operation::Redo).unwrap();
        while host.advance() {}
        assert_eq!(pair(&host, true), after);
        let back = pair(&reopen_survey(&host), true);
        println!("{offsets}: E2 and D2 before {before:?}, after Cut {after:?}, reopened {back:?}");
        assert_eq!(back, after);
        results.push((before, after));
    }
    assert_eq!(results[0], ([82., 82.], [82., 82.]));
    for (before, after) in results { assert_eq!(after, before); }
}

// Compare the grid's clock entry with the same date or time typed in a second General cell.
fn clock_entry(region: &str, time: bool, control: &str) -> [f64; 2] {
    use calc_skin::query::Query;
    let open = |bytes| {
        let options = calc_host::HostOptions {
            locale: Some(calc_host::FormatProfile::for_culture(region).unwrap()),
            ..Default::default()
        };
        SkinHost::new(HostSession::open(Arc::new(MemorySource::new(bytes)), &Default::default(), options).unwrap())
    };
    let host = open(blank_package());
    host.set_wall_clock(|| Some(46812. + 43170. / 86400.)); // 29 February 2028, 11:59:30
    let sheet = host.with_session(SelectionCause::Open, |b| Sheet::of(b.host().sheets()[0].id()));
    let port = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    let mut edit = edits(&host, &port);
    let put = |r, c, text: &str| Change::Model(ModelChange::Enter {
        at: Key(sheet.0, sheet.1, r, c), text: text.into(), over: false,
    });
    let readers = if time { ["=A1*1440", "=B1*1440"] } else { ["=COUNT(A1)", "=COUNT(B1)"] };
    edit(vec![put(1, 2, control), put(2, 1, readers[0]), put(2, 2, readers[1])]).unwrap();
    let read = |h: &SkinHost| h.with_session(SelectionCause::Open, |b| {
        let key = |c| CellKey::new(b.host().sheets()[0].id(), 2, c).unwrap();
        [1, 2].map(|c| calculated(b, key(c)))
    });
    let before = read(&host);
    let query = query::NowTextOf { time };
    let typed = query::NowTextOf::decode(port.ask(query.request(), BUDGET).unwrap()).unwrap().body;
    edit(vec![put(1, 1, &typed)]).unwrap();
    let live = read(&host);
    port.run(Operation::Undo).unwrap();
    while host.advance() {}
    assert_eq!(read(&host), before);
    port.run(Operation::Redo).unwrap();
    while host.advance() {}
    assert_eq!(read(&host), live);
    let mut bytes = vec![];
    host.with_session(SelectionCause::Open, |b| b.save_copy(&Default::default(), &mut bytes).unwrap());
    let back = open(bytes);
    back.with_session(SelectionCause::Open, |b| {
        assert!(b.dispatch(calc_host::SkinIntent::Rebuild).accepted());
        while b.has_pending_calculation() { b.advance_calculation(); }
    });
    let saved = read(&back);
    println!("{region}: {typed:?} and {control:?}, A2 and B2 live {live:?}, reopened {saved:?}");
    assert_eq!(saved, live);
    saved
}

#[test]
fn shortcut_time() {
    assert_eq!(clock_entry("sv-SE", true, "11:59"), [719.; 2]);
    assert_eq!(clock_entry("fi-FI", true, "11:59"), [719.; 2]);
}

#[test]
fn shortcut_date() {
    assert_eq!(clock_entry("de-DE", false, "29.02.2028"), [1.; 2]);
    let counts = [("hr-HR", "29.02.2028"), ("hu-HU", "2028. 02. 29"), ("ko-KR", "2028/2/29")]
        .map(|(region, control)| clock_entry(region, false, control));
    assert_eq!(counts, [[1.; 2]; 3]);
}

// Select Current Array should give the same two counts from either cell, regardless of the saved height.
#[test]
fn current_array_counts() {
    use calc_skin::query::Query;
    let connect = |h: &SkinHost| h.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    let mut results = Vec::new();
    for saved in [Some("2"), None, Some("3")] {
        let (start, sheet) = blank();
        let at = |r, c| Key(sheet.0, sheet.1, r, c);
        let put = |r, c, text: &str| Change::Model(ModelChange::Enter { at: at(r, c), text: text.into(), over: false });
        edits(&start, &connect(&start))(vec![
            put(1, 1, saved.unwrap_or("2")), put(2, 2, "=SEQUENCE(A1,1,13,7)"),
            put(1, 2, "=SUM(B2#)"), put(1, 4, "=SUM(D2:D4)"),
        ]).unwrap();
        let host = if saved.is_some() { reopen_survey(&start) } else { start };
        let port = connect(&host);
        let mut edit = edits(&host, &port);
        if saved == Some("3") { edit(vec![put(1, 1, "2")]).unwrap(); }
        edit(vec![put(4, 2, "97")]).unwrap();
        let current = Area(at(2, 2), at(3, 2));
        let q = query::Cells { interest: Interest::Area(current) };
        let cells = query::Cells::decode(port.ask(q.request(), BUDGET).unwrap()).unwrap().body.cells;
        let picks = [2, 3].map(|row| {
            let active = at(row, 2);
            let cell = cells.iter().find(|c| c.at == active).unwrap();
            assert_eq!(cell.spill, Some(SpillExtent::Filled(current)));
            let q = query::SpecialCellsOf { areas: vec![Area(active, active)], active, kind: SpecialCells::CurrentArray };
            let found = query::SpecialCellsOf::decode(port.ask(q.request(), BUDGET).unwrap()).unwrap().body;
            assert_eq!(found.active, active);
            let [area] = found.areas.as_slice() else { panic!("Expected one array") };
            *area
        });
        let workbook = port.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp.workbook;
        port.run(Operation::CopyCells { workbook, copy: 1, from: picks[0] }).unwrap();
        edit(vec![Change::Model(ModelChange::PasteCopied {
            copy: 1, to: Area(at(2, 4), at(2, 4)), contents: PasteContents::Values,
        })]).unwrap();
        let sums = |h: &SkinHost| h.with_session(SelectionCause::Open, |b| {
            [2, 4].map(|c| calculated(b, CellKey::new(b.host().sheets()[0].id(), 1, c).unwrap()))
        });
        let totals = sums(&host);
        assert_eq!(sums(&reopen_survey(&host)), totals);
        println!("Saved height {saved:?}, selections from B2 and B3 {picks:?}, source and pasted sums {totals:?}");
        results.push((picks, totals));
        assert_eq!(totals[0], 33.);
        if saved == Some("2") { assert_eq!((picks, totals), ([current; 2], [33.; 2])); }
    }
    for result in &results[1..] { assert_eq!(result, &results[0]); }
}

// A2 holds 20. It cannot be a blank row between 11 and 29.
#[test]
fn region_counts() {
    use calc_skin::query::Query;
    let mut results = Vec::new();
    for (spill, direct) in [(false, false), (true, true), (true, false)] {
        let (host, sheet) = blank();
        let port = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
        let mut edit = edits(&host, &port);
        let at = |r, c| Key(sheet.0, sheet.1, r, c);
        let put = |r, c, text: &str| Change::Model(ModelChange::Enter { at: at(r, c), text: text.into(), over: false });
        let mut cells = vec![put(3, 1, "29"), put(1, 5, "=COUNTBLANK(A1:A3)"), put(2, 5, "=SUM(A1:A3)"), put(3, 5, "=SUM(C1:C3)")];
        if spill { cells.push(put(1, 1, "=SEQUENCE(2,1,11,9)")); }
        else { cells.extend([put(1, 1, "11"), put(2, 1, "20")]); }
        edit(cells).unwrap();
        let full = Area(at(1, 1), at(3, 1));
        let picks = [1, 2, 3].map(|row| {
            let active = at(row, 1);
            let q = query::SpecialCellsOf { areas: vec![Area(active, active)], active, kind: SpecialCells::CurrentRegion };
            let found = query::SpecialCellsOf::decode(port.ask(q.request(), BUDGET).unwrap()).unwrap().body;
            let [area] = found.areas.as_slice() else { panic!("Expected one region") };
            *area
        });
        let from = if direct { full } else { picks[0] };
        let workbook = port.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp.workbook;
        port.run(Operation::CopyCells { workbook, copy: 1, from }).unwrap();
        edit(vec![Change::Model(ModelChange::PasteCopied {
            copy: 1, to: Area(at(1, 3), at(1, 3)), contents: PasteContents::Values,
        })]).unwrap();
        let read = |h: &SkinHost| h.with_session(SelectionCause::Open, |b| {
            [1, 2, 3].map(|r| calculated(b, CellKey::new(b.host().sheets()[0].id(), r, 5).unwrap()))
        });
        let counts = read(&host);
        assert_eq!(read(&reopen_survey(&host)), counts);
        println!("Spill {spill}, direct {direct}, regions {picks:?}, blanks, original and copied totals {counts:?}");
        assert_eq!(&counts[..2], &[0., 60.]);
        if !spill { assert_eq!(picks, [full; 3]); }
        if !spill || direct { assert_eq!(counts[2], 60.); }
        results.push((picks, counts));
    }
    assert_eq!(results[2], results[0]);
}

// Select A2:A3 explicitly. In both books A1 ends up filling those cells with 20 and 29.
#[test]
fn chart_spilled_counts() {
    let results = [true, false].map(|chart_first| {
        let (host, sheet) = blank();
        let port = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
        let mut edit = edits(&host, &port);
        let at = |r, c| Key(sheet.0, sheet.1, r, c);
        let put = |r, text: &str| Change::Model(ModelChange::Enter { at: at(r, 1), text: text.into(), over: false });
        let counts = || put(1, "=SEQUENCE(3,1,11,9)");
        if chart_first { edit(vec![put(1, "11"), put(2, "20"), put(3, "29")]).unwrap(); }
        else { edit(vec![counts()]).unwrap(); }
        edit(vec![Change::Model(ModelChange::InsertChart {
            selected: Area(at(2, 1), at(3, 1)), chart: ChartChoice::Column,
            shown: Area(at(1, 1), at(26, 15)), by_rows: None,
        })]).unwrap();
        if chart_first {
            edit(vec![Change::Model(ModelChange::ClearContents { areas: vec![Area(at(1, 1), at(3, 1))] })]).unwrap();
            edit(vec![counts()]).unwrap();
        }
        let read = |h: &SkinHost| h.with_session(SelectionCause::Open, |b| {
            let id = b.host().sheets()[0].id();
            assert_eq!([2, 3].map(|r| calculated(b, CellKey::new(id, r, 1).unwrap())), [20., 29.]);
            let charts = b.host().charts(id).0;
            assert_eq!(charts.len(), 1);
            charts[0].plots.iter().flat_map(|p| p.series.iter().map(|s| s.values.clone())).collect::<Vec<_>>()
        });
        let series = read(&host);
        assert_eq!(read(&reopen_survey(&host)), series);
        println!("Chart before SEQUENCE: {chart_first}, A2:A3 live and reopened series: {series:?}");
        series
    });
    assert_eq!(results[0], [vec![Some(20.), Some(29.)]]);
    assert_eq!(results[1], results[0]);
}

// The chart has its complete series. Compare the numbers stored with that reference in the file.
#[test]
fn saved_chart_counts() {
    let caches = [true, false].map(|open_chart| {
        let (start, sheet) = blank();
        let connect = |h: &SkinHost| h.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
        let at = |r, c| Key(sheet.0, sheet.1, r, c);
        let put = |r, text: &str| Change::Model(ModelChange::Enter { at: at(r, 1), text: text.into(), over: false });
        let selected = Area(at(1, 1), at(2, 1));
        {
            let port = connect(&start);
            let mut edit = edits(&start, &port);
            edit(vec![put(1, "71"), put(2, "74")]).unwrap();
            edit(vec![Change::Model(ModelChange::InsertChart {
                selected, chart: ChartChoice::Column, shown: Area(at(1, 1), at(26, 15)), by_rows: None,
            })]).unwrap();
        }
        let host = if open_chart { reopen_survey(&start) } else { start };
        let port = connect(&host);
        let mut edit = edits(&host, &port);
        edit(vec![Change::Model(ModelChange::ClearContents { areas: vec![selected] })]).unwrap();
        edit(vec![put(1, "=SEQUENCE(2,1,11,9)")]).unwrap();
        let live = |h: &SkinHost| h.with_session(SelectionCause::Open, |b| {
            let id = b.host().sheets()[0].id();
            assert_eq!([1, 2].map(|r| calculated(b, CellKey::new(id, r, 1).unwrap())), [11., 20.]);
            assert_eq!(b.host().charts(id).0[0].plots[0].series[0].values, [Some(11.), Some(20.)]);
        });
        live(&host);
        let back = reopen_survey(&host);
        live(&back);
        let cache = back.with_session(SelectionCause::Open, |b| {
            let id = b.host().sheets()[0].id();
            let series = &b.host().model().definitions().charts(id)[0].plots[0].series[0];
            let data = series.values.as_ref().unwrap();
            assert_eq!(data.formula.as_deref(), Some("Sheet1!$A$1:$A$2"));
            data.cache.clone()
        });
        println!("Reopened before changing counts: {open_chart}, live 11 and 20, saved points {cache:?}");
        cache
    });
    assert_eq!(caches[0], [Some("11".into()), Some("20".into())]);
    assert_eq!(caches[1], caches[0]);
}

// Change Sum to Count from the Total Row list. Recreating that row should not change the count.
#[test]
fn count_after_sum() {
    use calc_skin::query::Query;
    let (host, sheet) = blank();
    host.with_session(SelectionCause::Open, |book| {
        assert!(book.dispatch(calc_host::SkinIntent::SetDisplayedPrecision).accepted());
    });
    while host.advance() {}
    let port = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    let mut edit = edits(&host, &port);
    let at = |r| Key(sheet.0, sheet.1, r, 1);
    let put = |r, text: &str| Change::Model(ModelChange::Enter { at: at(r), text: text.into(), over: false });
    let show = |on| Change::Model(ModelChange::ChangeTable {
        at: at(2), change: TableEdit::Set { option: TableOption::TotalRow, on },
    });
    edit(vec![put(1, "North"), put(2, "11000"), put(3, "14000")]).unwrap();
    edit(vec![Change::Model(ModelChange::CreateTable {
        selected: Area(at(1), at(3)), headers: true, style: None, name: Some("Birds".into()),
    })]).unwrap();
    edit(vec![Change::Model(ModelChange::FormatCells {
        areas: vec![Area(at(2), at(3))],
        format: Box::new(CellFormatting { number_format: Some("0,".into()), ..Default::default() }),
    })]).unwrap();
    edit(vec![show(true)]).unwrap();
    let choices = || {
        let q = query::ColumnEntries { at: at(4), use_validation: true };
        query::ColumnEntries::decode(port.ask(q.request(), BUDGET).unwrap()).unwrap().body.totals.unwrap()
    };
    let menu = choices();
    assert_eq!(menu.functions[menu.chosen.unwrap() as usize].0, "Sum");
    let i = menu.functions.iter().position(|(name, _)| name == "Count").unwrap();
    edit(vec![put(4, &menu.functions[i].1)]).unwrap();
    let read = |h: &SkinHost| h.with_session(SelectionCause::Open, |book| {
        assert!(book.host().precision_as_displayed());
        let cell = CellKey::new(book.host().sheets()[0].id(), 4, 1).unwrap();
        let format = book.host().number_format(cell).unwrap_or("General").to_owned();
        (book.host().shown_formula(cell).unwrap(), format, calculated(book, cell))
    });
    assert_eq!(choices().chosen, Some(i as u32));
    let first = read(&host);
    assert_eq!(read(&reopen_survey(&host)), first);
    edit(vec![show(false)]).unwrap();
    edit(vec![show(true)]).unwrap();
    assert_eq!(choices().chosen, Some(i as u32));
    let again = read(&host);
    println!("Count live and reopened: {first:?}, after hiding and showing the row: {again:?}");
    assert_eq!((again.1.as_str(), again.2), ("General", 2.));
    assert_eq!(first, again);
}

// Filter by Selected Cell's Value should find the same heading above four nonblank counts.
#[test]
fn filter_region_counts() {
    let results = [(false, false), (true, true), (true, false)].map(|(spill, select_list)| {
        let (host, sheet) = blank();
        let port = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
        let mut edit = edits(&host, &port);
        let at = |r| Key(sheet.0, sheet.1, r, 1);
        let put = |at, text: &str| Change::Model(ModelChange::Enter { at, text: text.into(), over: false });
        let mut cells = vec![put(at(1), "Birds"), put(at(4), "29"), put(at(5), "38"),
            put(Key(sheet.0, sheet.1, 1, 3), "=SUBTOTAL(109,A2:A5)"),
            put(Key(sheet.0, sheet.1, 2, 3), "=COUNTBLANK(A2:A5)"),
        ];
        if spill {
            cells.push(put(at(2), "=SEQUENCE(2,1,11,9)"));
        } else {
            cells.extend([put(at(2), "11"), put(at(3), "20")]);
        }
        edit(cells).unwrap();
        if select_list {
            edit(vec![Change::Model(ModelChange::ToggleAutoFilter { selected: Area(at(1), at(5)) })]).unwrap();
        }
        edit(vec![Change::Model(ModelChange::FilterByCell { at: at(5), by: CellFilter::Value })]).unwrap();
        let read = |h: &SkinHost| h.with_session(SelectionCause::Open, |b| {
            let id = b.host().sheets()[0].id();
            assert_eq!(calculated(b, CellKey::new(id, 2, 3).unwrap()), 0.);
            let f = b.host().model().definitions().auto_filter(id).unwrap();
            assert_eq!(f.area.last().row(), 5);
            (f.area.first().row(), f.filtered_rows.iter().copied().collect::<Vec<_>>(), calculated(b, CellKey::new(id, 1, 3).unwrap()))
        });
        let live = read(&host);
        assert_eq!(read(&reopen_survey(&host)), live);
        println!("Spill {spill}, explicit list {select_list}: header row, hidden rows, subtotal {live:?}");
        live
    });
    assert_eq!(results[0], (1, vec![2, 3, 4], 38.));
    assert_eq!(results[1], results[0]);
    assert_eq!(results[2], results[0]);
}

// A shift must move the new entry below a shortened SEQUENCE, even when the file once had a spill there.
#[test]
fn shifted_bird_count() {
    let mut results = Vec::new();
    for table in [false, true] {
        let first = if table { 4 } else { 1 };
        for (saved, reopen_again, entry) in [("1", false, "29"), ("2", true, "29"), ("2", false, "=13+16"), ("2", false, "29")] {
            let (start, sheet) = blank();
            let connect = |h: &SkinHost| h.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
            let at = |r, c| Key(sheet.0, sheet.1, r, c);
            let put = |r, c, text: &str| Change::Model(ModelChange::Enter { at: at(r, c), text: text.into(), over: false });
            let mut cells = vec![put(1, 4, saved), put(first, 1, "=SEQUENCE(D1,1,11,9)"),
                put(2, 4, &format!("=SUM(A{first}:A{})", first + 1))];
            if table { cells.extend([put(1, 1, "13"), put(2, 1, "17")]); }
            edits(&start, &connect(&start))(cells).unwrap();
            let host = reopen_survey(&start);
            {
                let port = connect(&host);
                let mut edit = edits(&host, &port);
                if saved == "2" { edit(vec![put(1, 4, "1")]).unwrap(); }
                edit(vec![put(first + 1, 1, entry)]).unwrap();
            }
            let host = if reopen_again { reopen_survey(&host) } else { host };
            let read = |h: &SkinHost, row| h.with_session(SelectionCause::Open, |b| {
                let id = b.host().sheets()[0].id();
                let next = CellKey::new(id, row + 1, 1).unwrap();
                let page = calc_host::project(b.host(), &calc_host::ProjectionRequest { cells: vec![next] }).unwrap();
                assert_eq!(calculated(b, CellKey::new(id, row, 1).unwrap()), 11.);
                (page.cells()[0].value().shown().and_then(|v| v.as_number()), calculated(b, CellKey::new(id, 2, 4).unwrap()))
            });
            let before = read(&host, first);
            assert_eq!(before, (Some(29.), 40.));
            let port = connect(&host);
            let change = if table {
                ModelChange::CreateTable { selected: Area(at(1, 1), at(2, 1)), headers: false, style: None, name: Some("Birds".into()) }
            } else {
                ModelChange::InsertCells { selected: Area(at(1, 1), at(1, 1)), shift: InsertShift::Down }
            };
            edits(&host, &port)(vec![Change::Model(change)]).unwrap();
            let after = read(&host, first + 1);
            assert_eq!(read(&reopen_survey(&host), first + 1), after);
            port.run(Operation::Undo).unwrap();
            while host.advance() {}
            assert_eq!(read(&host, first), before);
            port.run(Operation::Redo).unwrap();
            while host.advance() {}
            assert_eq!(read(&host, first + 1), after);
            println!("Table {table}, saved height {saved}, reopened again {reopen_again}, entry {entry}: moved cell and sum {after:?}");
            results.push(after);
        }
    }
    for result in results { assert_eq!(result, (Some(29.), 40.)); }
}

// None of the selected numbers belongs to a multi-cell result any more.
#[test]
fn table_after_shrink() {
    let (start, sheet) = blank();
    let connect = |h: &SkinHost| h.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    let at = |r, c| Key(sheet.0, sheet.1, r, c);
    let put = |r, c, text: &str| Change::Model(ModelChange::Enter { at: at(r, c), text: text.into(), over: false });
    edits(&start, &connect(&start))(vec![put(1, 4, "2"), put(1, 1, "=SEQUENCE(D1,1,11,9)"), put(2, 4, "=SUM(A1:A3)")]).unwrap();
    let total = |h: &SkinHost| h.with_session(SelectionCause::Open, |b| calculated(b, CellKey::new(b.host().sheets()[0].id(), 2, 4).unwrap()));
    let mut accepted = Vec::new();
    for first in [1, 2] {
        for again in [true, false] {
            let host = reopen_survey(&start);
            assert_eq!(total(&host), 31.);
            {
                let port = connect(&host);
                let mut edit = edits(&host, &port);
                edit(vec![put(1, 4, "1")]).unwrap();
                assert_eq!(total(&host), 11.);
                edit(vec![put(2, 1, "29"), put(3, 1, "38")]).unwrap();
            }
            let host = if again { reopen_survey(&host) } else { host };
            assert_eq!(total(&host), 78.);
            let result = edits(&host, &connect(&host))(vec![Change::Model(ModelChange::CreateTable {
                selected: Area(at(first, 1), at(first + 1, 1)), headers: false, style: None, name: Some("Birds".into()),
            })]);
            println!("Starting row {first}, reopened again {again}: {result:?}");
            assert_eq!(total(&host), 78.);
            assert_eq!(total(&reopen_survey(&host)), 78.);
            accepted.push(result.is_ok());
        }
    }
    assert_eq!(accepted, [true; 4]);
}

/// Beside shifted-bird-count.md: what was entered where a dynamic array reached in the file also takes part in a sort.
#[test]
fn a_sort_moves_what_was_entered_where_an_array_once_reached() {
    let (start, sheet) = blank();
    let connect = |h: &SkinHost| h.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    let at = |r, c| Key(sheet.0, sheet.1, r, c);
    let put = |r, c, text: &str| Change::Model(ModelChange::Enter { at: at(r, c), text: text.into(), over: false });
    edits(&start, &connect(&start))(vec![
        put(1, 1, "1"), put(2, 1, "2"), put(1, 4, "2"), put(1, 2, "=SEQUENCE($D$1,1,11,9)"),
    ]).unwrap();
    let host = reopen_survey(&start);
    let port = connect(&host);
    let mut edit = edits(&host, &port);
    edit(vec![put(1, 4, "1")]).unwrap();
    edit(vec![put(2, 2, "29")]).unwrap();
    edit(vec![Change::Model(ModelChange::SortRows {
        selected: Area(at(1, 1), at(2, 2)), keys: vec![RowSort { column: 0, descending: true }], header: false,
        case_sensitive: false, orders: vec![],
    })]).unwrap();
    edit(vec![put(1, 6, "=B1*100+B2")]).unwrap();
    let read = |h: &SkinHost| h.with_session(SelectionCause::Open, |b| {
        calculated(b, CellKey::new(b.host().sheets()[0].id(), 1, 6).unwrap())
    });
    assert_eq!(read(&host), 2911.);
    assert_eq!(read(&reopen_survey(&host)), 2911.);
}

/// Beside cut-named-offset.md: a name that gives an array instead of a range still gives OFFSET all its numbers.
#[test]
fn an_offset_in_a_name_takes_all_of_a_named_array() {
    let (host, sheet) = blank();
    let port = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    let mut edit = edits(&host, &port);
    let put = |r, c, text: &str| Change::Model(ModelChange::Enter { at: Key(sheet.0, sheet.1, r, c), text: text.into(), over: false });
    let define = |name: &str, formula: &str| Change::Model(ModelChange::Name {
        scope: NameScope::Workbook, change: NameChange::Define { name: name.into(), formula: formula.into(), comment: None },
    });
    edit(vec![put(1, 2, "11"), put(2, 2, "29")]).unwrap();
    edit(vec![define("Steps", "={0;1}")]).unwrap();
    edit(vec![define("Birds", "=SUBTOTAL(9,OFFSET(Sheet1!$B$1,Steps,0,1))")]).unwrap();
    edit(vec![put(5, 4, "=SUM(Birds)")]).unwrap();
    let sum = host.with_session(SelectionCause::Open, |b| calculated(b, CellKey::new(b.host().sheets()[0].id(), 5, 4).unwrap()));
    assert_eq!(sum, 40.);
}

/// Engine case trialmeet-blocker: Excel saves `B1:B2` as what the array fills after a what-if table tried a blank in B2, and
/// the 9 there is no entry any more. Our own file keeps it as one.
#[test]
fn a_number_in_an_arrays_way_stays_an_entry_beside_a_table_that_tries_a_blank() {
    let (host, sheet) = blank();
    let port = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    let mut edit = edits(&host, &port);
    let at = |r, c| Key(sheet.0, sheet.1, r, c);
    let put = |r, c, text: &str| Change::Model(ModelChange::Enter { at: at(r, c), text: text.into(), over: false });
    edit(vec![put(2, 2, "9"), put(1, 2, "=SEQUENCE(2)"), put(3, 7, "=B2"), put(5, 6, "5"), put(1, 4, "=IFERROR(B1,40)+B2")]).unwrap();
    edit(vec![Change::Model(ModelChange::DataTable {
        area: Area(at(3, 6), at(5, 7)), row_input: None, column_input: Some(at(2, 2)),
    })]).unwrap();
    let read = |h: &SkinHost| h.with_session(SelectionCause::Open, |b| {
        let id = b.host().sheets()[0].id();
        let entry = b.host().model().cell(CellKey::new(id, 2, 2).unwrap()).cloned();
        (entry, calculated(b, CellKey::new(id, 1, 4).unwrap()))
    });
    let expected = (calc_host::interpret_entry("9").unwrap(), 49.);
    assert_eq!(read(&host), expected);
    assert_eq!(read(&reopen_survey(&host)), expected);
}

// duplicate-bird-counts.md: Remove Duplicates removes a whole record, or leaves the sheet alone if it can't split a spill.
#[test]
fn duplicate_bird_counts() {
    use calc_skin::query::Query;
    let mut finished = Vec::new();
    for spill in [None, Some(1), Some(2)] {
        let (host, sheet) = blank();
        let port = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
        let mut edit = edits(&host, &port);
        let at = |r, c| Key(sheet.0, sheet.1, r, c);
        let put = |r, c, text: &str| Change::Model(ModelChange::Enter { at: at(r, c), text: text.into(), over: false });
        let mut entries = vec![put(1, 4, "=SUM(A1:A2)"), put(2, 4, "=SUM(B1:B2)")];
        if spill == Some(1) {
            entries.push(put(1, 1, "=SEQUENCE(2,1,11,0)"));
        } else {
            entries.extend([put(1, 1, "11"), put(2, 1, "11")]);
        }
        if spill == Some(2) {
            entries.push(put(1, 2, "=SEQUENCE(2,1,29,9)"));
        } else {
            entries.extend([put(1, 2, "29"), put(2, 2, "38")]);
        }
        edit(entries).unwrap();
        let sums = |h: &SkinHost| h.with_session(SelectionCause::Open, |b| {
            [1, 2].map(|r| calculated(b, CellKey::new(b.host().sheets()[0].id(), r, 4).unwrap()))
        });
        let selected = Area(at(1, 1), at(2, 2));
        let q = query::DuplicatesIn { selected, columns: vec![0], header: Some(false) };
        let before = sums(&host);
        assert_eq!(before, [22., 67.]);
        let result = port.ask(q.request(), BUDGET).and_then(|reply| {
            let found = query::DuplicatesIn::decode(reply).unwrap().body;
            assert_eq!((found.area, found.removed, found.remaining), (selected, 1, 1));
            edit(vec![Change::Model(ModelChange::RemoveDuplicates { selected, columns: vec![0], header: Some(false) })])
        });
        let after = sums(&host);
        println!("Spill column {spill:?}: {result:?}, sums {before:?} to {after:?}");
        assert_eq!(sums(&reopen_survey(&host)), after);
        if spill.is_some() && matches!(result, Err(Refusal::Excel { .. })) {
            assert_eq!(after, before);
            continue;
        }
        result.unwrap();
        port.run(Operation::Undo).unwrap();
        while host.advance() {}
        assert_eq!(sums(&host), before);
        port.run(Operation::Redo).unwrap();
        while host.advance() {}
        assert_eq!(sums(&host), after);
        finished.push(after);
    }
    for sums in finished { assert_eq!(sums, [11., 29.]); }
}

// saved-chart-code.md: the file's copy of a series name follows the text of its cell.
#[test]
fn saved_chart_code() {
    let results = [(false, "7"), (true, "009"), (true, "7")].map(|(opened, code)| {
        let (start, sheet) = blank();
        let connect = |h: &SkinHost| h.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
        let at = |r, c| Key(sheet.0, sheet.1, r, c);
        let put = |r, text: &str| Change::Model(ModelChange::Enter { at: at(r, 1), text: text.into(), over: false });
        {
            let port = connect(&start);
            let mut edit = edits(&start, &port);
            edit(vec![put(1, "'007"), put(2, "29")]).unwrap();
            edit(vec![Change::Model(ModelChange::InsertChart {
                selected: Area(at(1, 1), at(2, 1)), chart: ChartChoice::Column,
                shown: Area(at(1, 1), at(26, 15)), by_rows: None,
            })]).unwrap();
        }
        let saved = |h: &SkinHost, expected: &str| reopen_survey(h).with_session(SelectionCause::Open, |b| {
            let id = b.host().sheets()[0].id();
            let live = &b.host().charts(id).0[0].plots[0].series[0];
            assert_eq!(live.name, expected);
            assert_eq!(live.values, [Some(29.)]);
            let name = b.host().model().definitions().charts(id)[0].plots[0].series[0].name.as_ref().unwrap();
            assert!(!name.numeric);
            assert_eq!(name.formula.as_deref(), Some("Sheet1!$A$1"));
            name.cache.clone()
        });
        let host = if opened { reopen_survey(&start) } else { start };
        let port = connect(&host);
        edits(&host, &port)(vec![put(1, &format!("'{code}"))]).unwrap();
        let after = saved(&host, code);
        port.run(Operation::Undo).unwrap();
        while host.advance() {}
        assert_eq!(saved(&host, "007"), [Some("007".into())]);
        port.run(Operation::Redo).unwrap();
        while host.advance() {}
        assert_eq!(saved(&host, code), after);
        println!("Opened chart: {opened}, series name: {code}, saved text: {after:?}");
        (after, code)
    });
    for (cache, code) in results { assert_eq!(cache, [Some(code.to_owned())]); }
}

fn settle(window: &WireSession) {
    for _ in 0..100 {
        if window.tick(std::time::Duration::ZERO, 64).is_empty() && !window.host().has_pending_calculation() && !window.has_pending_frame() {
            return;
        }
    }
    panic!("window did not settle");
}

// calculate-both-copies.md: every Calculate Now applies to both copies of the same one-cell workbook. One that comes while
// another still waits joins it, in both.
#[test]
fn calculate_both_copies() {
    use calc_host::CalcEvent;

    let (base, sheet) = blank();
    let classic = |host: &SkinHost| host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    let port = classic(&base);
    let mut edit = edits(&base, &port);
    edit(vec![Change::Model(ModelChange::Iteration(IterationChoice {
        enabled: true, max_iterations: 100, max_change_bits: 0.5f64.to_bits(),
    }))]).unwrap();
    edit(vec![Change::Model(ModelChange::Enter {
        at: Key(sheet.0, sheet.1, 1, 1), text: "=A1+1".into(), over: false,
    })]).unwrap();
    let mut bytes = Vec::new();
    base.with_session(SelectionCause::Open, |b| b.save_copy(&Default::default(), &mut bytes).unwrap());

    let results = [(0, true), (1, true), (0, false), (1, false)].map(|(active, wait)| {
        let window = WireSession::open_blank(Default::default()).unwrap();
        let host = window.host();
        host.follow_active_workbook();
        let p = classic(host);
        p.welcome().unwrap();
        let request = |id, op, bytes| {
            let reply = p.handle(Packet { envelope: Envelope::new(id, Message::WorkbookRequest(op)), bytes });
            assert_eq!(reply.envelope.request, id);
            let Message::WorkbookReply(WorkbookReply::Stamp(stamp)) = reply.envelope.message else {
                panic!("request {id}: {:?}", reply.envelope.message);
            };
            stamp.workbook
        };
        let books = [(1, "Finch.xlsx"), (2, "Robin.xlsx")].map(|(id, name)| {
            let book = request(id, WorkbookRequest::Open { name: name.into() }, Some(bytes.clone()));
            settle(&window);
            (book, host.runtime().session_of(host.shown_workbook().unwrap()).unwrap())
        });
        assert_ne!(books[0].0, books[1].0);
        let show = |to| {
            if host.workbook_id() != Some(to) { p.run(Operation::SwitchWorkbook { to }).unwrap(); }
            settle(&window);
            assert_eq!(host.workbook_id(), Some(to));
        };
        show(books[active].0);
        p.run(Operation::SetCalculation(CalculationMode::Manual)).unwrap();
        settle(&window);
        let calculate = |id| {
            let op = Operation::Calculate { scope: SourceRef::Workbook };
            assert_eq!(request(id, WorkbookRequest::Run(op), None), books[active].0);
        };
        calculate(3);
        settle(&window);
        let read = || books.each_ref().map(|(_, session)| {
            let book = session.borrow();
            assert!(!book.has_unfinished_calculation());
            calculated(&book, CellKey::new(book.host().sheets()[0].id(), 1, 1).unwrap())
        });
        let start = read();
        assert_eq!(start[0], start[1]);
        for (_, session) in &books { session.borrow_mut().take_calculation_events(); }
        for id in 4..=6 {
            calculate(id);
            if wait { settle(&window); }
        }
        settle(&window);
        let end = read();
        let counts = books.each_ref().map(|(_, session)| {
            let events = session.borrow_mut().take_calculation_events();
            let mut starts = Vec::new();
            let mut ends = Vec::new();
            for event in events {
                match event {
                    CalcEvent::Admitted(a) => starts.push(a.command),
                    CalcEvent::Completed(c) => ends.push(c.command),
                    _ => (),
                }
            }
            assert_eq!(starts, ends);
            ends.len()
        });
        show(books[active].0);
        let sheet = Sheet::of(books[active].1.borrow().host().sheets()[0].id());
        let one = |c| { let k = Key(sheet.0, sheet.1, 1, c); Area(k, k) };
        p.run(Operation::CopyCells { workbook: books[active].0, copy: 1, from: one(1) }).unwrap();
        edits(host, &p)(vec![Change::Model(ModelChange::PasteCopied {
            copy: 1, to: one(2), contents: PasteContents::Values,
        })]).unwrap();
        let copied = reopen_survey(host).read_session(|b| {
            b.host().model().cell(CellKey::new(b.host().sheets()[0].id(), 1, 2).unwrap()).cloned()
        }).unwrap();
        println!("active {active}, wait {wait}: {start:?} -> {end:?}, commands {counts:?}, reopened B1 {copied:?}");
        assert_eq!(copied, calc_host::interpret_entry(&end[active].to_string()).unwrap());
        (counts, [end[0] - start[0], end[1] - start[1]])
    });
    let [waited, both] = [([3, 3], [300., 300.]), ([2, 2], [200., 200.])];
    assert_eq!(results, [waited, waited, both, both]);
}

// calculate-other-sheet.md: a calculation of one sheet leaves the waiting one of the workbook to come after it.
#[test]
fn calculate_other_sheet() {
    use calc_host::{CalcEvent, CalcScope, CompletionOutcome, ProjectedValue, ProjectionRequest};

    let results = [(64, false), (65, true), (65, false)].map(|(rows, wait)| {
        let window = WireSession::open_blank(Default::default()).unwrap();
        window.welcome().unwrap();
        let host = window.host();
        host.follow_active_workbook();
        let port = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
        port.welcome().unwrap();
        let sheet = |i: usize| host.read_session(|b| Sheet::of(b.host().sheets()[i].id())).unwrap();
        let first = sheet(0);
        let mut edit = edits(host, &port);
        edit(vec![Change::Model(ModelChange::InsertWorksheetAfter { after: first })]).unwrap();
        let other = sheet(1);
        let at = |s: Sheet, r, c| Key(s.0, s.1, r, c);
        let put = |at, text: &str| Change::Model(ModelChange::Enter { at, text: text.into(), over: false });
        let mut cells: Vec<_> = (1..=rows).map(|r| put(at(first, r, 1), "=ROW()")).collect();
        cells.extend([put(at(other, 1, 1), "11"), put(at(other, 1, 2), "=A1+29")]);
        edit(cells).unwrap();
        port.run(Operation::SetCalculation(CalculationMode::Manual)).unwrap();
        port.run(Operation::Calculate { scope: SourceRef::Workbook }).unwrap();
        settle(&window);
        let total = CellKey::new(other.id(), 1, 2).unwrap();
        let read = || host.read_session(|book| {
            assert!(!book.has_unfinished_calculation());
            let page = calc_host::project(book.host(), &ProjectionRequest { cells: vec![total] }).unwrap();
            let value = page.cells()[0].value();
            assert!(matches!(value, ProjectedValue::Stale(_) | ProjectedValue::Calculated { .. }));
            (value.shown().unwrap().as_number().unwrap(), matches!(value, ProjectedValue::Stale(_)))
        }).unwrap();
        assert_eq!(read(), (40., false));
        edit(vec![put(at(other, 1, 1), "23")]).unwrap();
        assert_eq!(read(), (40., true));
        let select = |sheet, seq| {
            let a1 = at(sheet, 1, 1);
            let target = SourceRef::Cells { sheet, areas: vec![Area(a1, a1)] };
            port.select(Selection { seq: 0, target, active: Some(a1), grouped: vec![], item: None }, seq).unwrap();
        };
        select(first, 1);
        host.with_session(SelectionCause::Open, |b| b.take_calculation_events());
        let workbook = port.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp.workbook;
        for (id, scope) in [(1, SourceRef::Sheet(first)), (2, SourceRef::Workbook), (3, SourceRef::Sheet(first))] {
            let msg = Message::WorkbookRequest(WorkbookRequest::Run(Operation::Calculate { scope }));
            let reply = port.handle(Packet { envelope: Envelope::new(id, msg), bytes: None }).envelope;
            assert_eq!(reply.request, id);
            assert!(matches!(&reply.message, Message::WorkbookReply(WorkbookReply::Stamp(s)) if s.workbook == workbook), "{reply:?}");
            if wait && id == 2 { settle(&window); }
        }
        settle(&window);
        let mut runs = String::new();
        let mut completed = 0;
        for event in host.with_session(SelectionCause::Open, |b| b.take_calculation_events()) {
            match event {
                CalcEvent::Admitted(a) => runs.push(match a.scope {
                    CalcScope::Sheet(s) if s == first.id() => 'S',
                    CalcScope::Workbook => 'F',
                    _ => panic!("unexpected scope"),
                }),
                CalcEvent::Completed(c) => {
                    assert_eq!(c.outcome, CompletionOutcome::Complete);
                    assert_eq!(c.coverage.refused, 0);
                    completed += 1;
                }
                CalcEvent::Superseded(_) => panic!("unexpected supersession"),
                _ => (),
            }
        }
        assert_eq!(completed, runs.len());
        select(other, 2);
        let shown = read();
        let one = |c| { let k = at(other, 1, c); Area(k, k) };
        port.run(Operation::CopyCells { workbook, copy: 1, from: one(2) }).unwrap();
        edit(vec![Change::Model(ModelChange::PasteCopied { copy: 1, to: one(3), contents: PasteContents::Values })]).unwrap();
        port.run(Operation::Calculate { scope: SourceRef::Workbook }).unwrap();
        settle(&window);
        assert_eq!(read(), (52., false));
        let copied = reopen_survey(host).read_session(|book| {
            let id = book.host().sheets()[1].id();
            assert_eq!(calculated(book, CellKey::new(id, 1, 2).unwrap()), 52.);
            book.host().model().cell(CellKey::new(id, 1, 3).unwrap()).cloned()
        }).unwrap();
        println!("{rows} rows, wait {wait}: runs {runs}, B1 (value, stale) {shown:?}, reopened C1 {copied:?}");
        assert_eq!(copied, calc_host::interpret_entry(&shown.0.to_string()).unwrap());
        shown
    });
    assert_eq!(results, [(52., false); 3]);
}

// shortened-chart-counts.md: a saved chart forgets the cells that a shorter spill left.
#[test]
fn shortened_chart_counts() {
    let points = [false, true].map(|chart_before_open| {
        let (start, sheet) = blank();
        let connect = |h: &SkinHost| h.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
        let at = |r, c| Key(sheet.0, sheet.1, r, c);
        let put = |c, text: &str| Change::Model(ModelChange::Enter { at: at(1, c), text: text.into(), over: false });
        let chart = || Change::Model(ModelChange::InsertChart {
            selected: Area(at(1, 1), at(2, 1)), chart: ChartChoice::Column,
            shown: Area(at(1, 1), at(26, 15)), by_rows: Some(false),
        });
        {
            let port = connect(&start);
            let mut edit = edits(&start, &port);
            edit(vec![put(2, "2"), put(1, "=SEQUENCE(B1,1,B1)")]).unwrap();
            if chart_before_open { edit(vec![chart()]).unwrap(); }
        }
        let host = reopen_survey(&start);
        let port = connect(&host);
        let mut edit = edits(&host, &port);
        if !chart_before_open { edit(vec![chart()]).unwrap(); }
        let live = |h: &SkinHost| h.with_session(SelectionCause::Open, |b| {
            let id = b.host().sheets()[0].id();
            let charts = b.host().charts(id).0;
            let series = &charts[0].plots[0].series[0];
            assert!(!series.cached);
            series.values.clone()
        });
        assert_eq!(live(&host), [Some(2.), Some(3.)]);
        edit(vec![put(2, "1")]).unwrap();
        let back = reopen_survey(&host);
        for h in [&host, &back] {
            h.with_session(SelectionCause::Open, |b| {
                let id = b.host().sheets()[0].id();
                assert_eq!(calculated(b, CellKey::new(id, 1, 1).unwrap()), 1.);
                let request = calc_host::ProjectionRequest { cells: vec![CellKey::new(id, 2, 1).unwrap()] };
                let page = calc_host::project(b.host(), &request).unwrap();
                assert!(matches!(page.cells()[0].value(), calc_host::ProjectedValue::Empty));
            });
            assert_eq!(live(h), [Some(1.), None]);
        }
        let saved = back.with_session(SelectionCause::Open, |b| {
            let id = b.host().sheets()[0].id();
            let series = &b.host().model().definitions().charts(id)[0].plots[0].series[0];
            let data = series.values.as_ref().unwrap();
            assert_eq!(data.formula.as_deref(), Some("Sheet1!$A$1:$A$2"));
            assert!(data.cache.len() <= 2);
            [0, 1].map(|i| data.cache.get(i).and_then(Option::as_deref).map(|s| s.parse::<f64>().unwrap()))
        });
        println!("Chart before reopening: {chart_before_open}, live [1, blank], saved {saved:?}");
        saved
    });
    assert_eq!(points[0], [Some(1.), None]);
    assert_eq!(points[1], points[0]);
}

// The same for its labels.
#[test]
fn shortened_chart_labels() {
    let (start, sheet) = blank();
    let at = |r, c| Key(sheet.0, sheet.1, r, c);
    let put = |r, c, text: &str| Change::Model(ModelChange::Enter { at: at(r, c), text: text.into(), over: false });
    let connect = |h: &SkinHost| h.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    {
        let port = connect(&start);
        let mut edit = edits(&start, &port);
        edit(vec![
            put(1, 4, "Wren"), put(1, 5, "29"), put(2, 4, "Robin"), put(2, 5, "37"),
            put(1, 1, "=FILTER(D1:D2,E1:E2>0)"),
            put(1, 2, "=SUMIF(D1:D2,A1,E1:E2)"), put(2, 2, "=SUMIF(D1:D2,A2,E1:E2)"),
        ]).unwrap();
        edit(vec![Change::Model(ModelChange::InsertChart {
            selected: Area(at(1, 1), at(2, 2)), chart: ChartChoice::Column,
            shown: Area(at(7, 1), at(27, 16)), by_rows: Some(false),
        })]).unwrap();
    }
    let saved = |h: &SkinHost| h.with_session(SelectionCause::Open, |b| {
        let id = b.host().sheets()[0].id();
        let series = &b.host().model().definitions().charts(id)[0].plots[0].series[0];
        let labels = series.categories.as_ref().unwrap();
        let counts = series.values.as_ref().unwrap();
        assert_eq!(labels.formula.as_deref(), Some("Sheet1!$A$1:$A$2"));
        assert_eq!(counts.formula.as_deref(), Some("Sheet1!$B$1:$B$2"));
        assert!(labels.cache.len() <= 2);
        assert_eq!(counts.cache.len(), 2);
        let names = [0, 1].map(|i| labels.cache.get(i).cloned().flatten());
        let values = [0, 1].map(|i| counts.cache[i].as_ref().unwrap().parse::<f64>().unwrap());
        (names, values)
    });
    let host = reopen_survey(&start);
    assert_eq!(saved(&host), ([Some("Wren".into()), Some("Robin".into())], [29., 37.]));
    edits(&host, &connect(&host))(vec![put(1, 5, "0")]).unwrap();
    let back = reopen_survey(&host);
    for h in [&host, &back] {
        h.with_session(SelectionCause::Open, |b| {
            let id = b.host().sheets()[0].id();
            assert_eq!(calculated(b, CellKey::new(id, 1, 2).unwrap()), 37.);
            assert_eq!(calculated(b, CellKey::new(id, 2, 2).unwrap()), 0.);
            let charts = b.host().charts(id).0;
            let live = &charts[0].plots[0].series[0];
            assert!(!live.cached);
            assert_eq!(live.values, [Some(37.), Some(0.)]);
            assert_eq!(calc_host::chart::text_of(live.categories[0].as_ref().unwrap()), "Robin");
            assert!(live.categories[1].is_none());
        });
    }
    let (labels, counts) = saved(&back);
    assert_eq!(counts, [37., 0.]);
    assert_eq!(labels, [Some("Robin".into()), None]);
}

// two-site-tabs.md: a reference finds the sheet of its very name.
#[test]
fn two_site_tabs() {
    let results = ["Kïr", "Kır"].map(|name| {
        let (host, first) = blank();
        let port = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
        let mut edit = edits(&host, &port);
        edit(vec![Change::Model(ModelChange::InsertWorksheetAfter { after: first })]).unwrap();
        let other = host.read_session(|b| Sheet::of(b.host().sheets()[1].id())).unwrap();
        let rename = |sheet, text: &str| Change::Model(ModelChange::RenameSheet { sheet, name: text.into() });
        let put = |s: Sheet, c, text: &str| Change::Model(ModelChange::Enter {
            at: Key(s.0, s.1, 1, c), text: text.into(), over: false,
        });
        edit(vec![rename(other, "Kir")]).unwrap();
        edit(vec![put(first, 1, "11"), put(other, 1, "29")]).unwrap();
        edit(vec![put(first, 2, "=A1+Kir!A1")]).unwrap();
        let read = |h: &SkinHost, label: &str| h.read_session(|b| {
            let tabs = b.host().sheets();
            for (tab, text, count) in [(&tabs[0], label, "11"), (&tabs[1], "Kir", "29")] {
                assert_eq!(tab.name().text().to_string_lossy(), text);
                let key = CellKey::new(tab.id(), 1, 1).unwrap();
                assert_eq!(b.host().model().cell(key).cloned(), calc_host::interpret_entry(count).unwrap());
            }
            let total = CellKey::new(tabs[0].id(), 1, 2).unwrap();
            (b.host().shown_formula(total).unwrap(), calculated(b, total))
        }).unwrap();
        let original = read(&host, "Sheet1");
        assert_eq!(original, ("=A1+Kir!A1".into(), 40.));
        edit(vec![rename(first, name)]).unwrap();
        let renamed = read(&host, name);
        let run = |op| { port.run(op).unwrap(); while host.advance() {} };
        run(Operation::Undo);
        assert_eq!(read(&host, "Sheet1"), original);
        run(Operation::Redo);
        assert_eq!(read(&host, name), renamed);
        run(Operation::CalculateFull);
        assert_eq!(read(&host, name), renamed);
        assert_eq!(read(&reopen_survey(&host), name), renamed);
        // Restore the original spelling by hand instead of undoing the rename.
        edit(vec![rename(first, "Sheet1")]).unwrap();
        let restored = read(&host, "Sheet1");
        assert_eq!(read(&reopen_survey(&host), "Sheet1"), restored);
        println!("{name} and Kir: after rename {renamed:?}, after restoring Sheet1 {restored:?}");
        (original, renamed, restored)
    });
    for (original, renamed, restored) in results {
        assert_eq!(restored, original);
        assert_eq!(renamed, original);
    }
}

// The same when the other sheet is copied and deleted.
#[test]
fn surviving_site() {
    for name in ["Kïr", "Kır"] {
        let (host, first) = blank();
        let port = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
        let mut edit = edits(&host, &port);
        let tab = |i: usize| host.read_session(|b| Sheet::of(b.host().sheets()[i].id())).unwrap();
        let put = |s: Sheet, c, text: &str| Change::Model(ModelChange::Enter {
            at: Key(s.0, s.1, 1, c), text: text.into(), over: false,
        });
        edit(vec![Change::Model(ModelChange::InsertWorksheetAfter { after: first })]).unwrap();
        let second = tab(1);
        edit(vec![Change::Model(ModelChange::RenameSheet { sheet: second, name: "Kir".into() })]).unwrap();
        let formula = "=IFERROR(Kir!A1,0)+1";
        edit(vec![put(first, 1, "11"), put(second, 1, "29")]).unwrap();
        edit(vec![put(first, 2, formula), put(second, 2, formula)]).unwrap();
        let read = |h: &SkinHost| h.read_session(|b| [0, 1].map(|i| {
            let at = CellKey::new(b.host().sheets()[i].id(), 1, 2).unwrap();
            (b.host().shown_formula(at).unwrap(), calculated(b, at))
        })).unwrap();
        assert_eq!(read(&host), [(formula.into(), 30.), (formula.into(), 30.)]);
        edit(vec![Change::Model(ModelChange::RenameSheet { sheet: first, name: name.into() })]).unwrap();
        edit(vec![Change::Model(ModelChange::CopySheet { sheet: first, before: None })]).unwrap();
        let copy = tab(2);
        edit(vec![Change::Model(ModelChange::DeleteSheet { sheet: first, confirmed: true })]).unwrap();
        assert_eq!([tab(0), tab(1)], [second, copy]);
        edit(vec![put(second, 1, "53"), put(copy, 1, "7")]).unwrap();
        let live = read(&host);
        let opened = read(&reopen_survey(&host));
        println!("Removed {name}, Kir and the copy: live {live:?}, reopened {opened:?}");
        let expected = [(formula.into(), 54.), (formula.into(), 54.)];
        assert_eq!(opened, expected);
        assert_eq!(live, expected);
    }
}

#[test]
fn copied_local_name() {
    for (global, refers_to) in [("Æther", "=Sheet1!$A$1"), ("Aether", "=11"), ("Aether", "=Sheet1!$A$1")] {
        let (host, sheet) = blank();
        let port = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
        let mut edit = edits(&host, &port);
        let put = |s: Sheet, col, text: &str| Change::Model(ModelChange::Enter {
            at: Key(s.0, s.1, 1, col), text: text.into(), over: false,
        });
        let define = |scope, name: &str, formula: &str| Change::Model(ModelChange::Name {
            scope, change: NameChange::Define { name: name.into(), formula: formula.into(), comment: None },
        });
        edit(vec![put(sheet, 1, "11")]).unwrap();
        edit(vec![define(NameScope::Workbook, global, refers_to)]).unwrap();
        edit(vec![define(NameScope::Sheet(sheet), "Æther", "=29")]).unwrap();
        edit(vec![put(sheet, 2, "=Æther")]).unwrap();
        let read = |h: &SkinHost, i: usize| h.read_session(|b| {
            let at = CellKey::new(b.host().sheets()[i].id(), 1, 2).unwrap();
            assert_eq!(b.host().shown_formula(at).as_deref(), Some("=Æther"));
            calculated(b, at)
        }).unwrap();
        assert_eq!(read(&host, 0), 29.);
        edit(vec![Change::Model(ModelChange::CopySheet { sheet, before: None })]).unwrap();
        let copied = read(&host, 1);
        let copy = host.read_session(|b| Sheet::of(b.host().sheets()[1].id())).unwrap();
        edit(vec![put(copy, 1, "47")]).unwrap();
        let edited = read(&host, 1);
        let run = |op| { port.run(op).unwrap(); while host.advance() {} };
        run(Operation::Undo);
        assert_eq!(read(&host, 1), copied);
        run(Operation::Redo);
        assert_eq!(read(&host, 1), edited);
        let back = reopen_survey(&host);
        assert_eq!(read(&back, 0), 29.);
        let reopened = read(&back, 1);
        println!("Workbook {global} {refers_to}: copied {copied}, edited {edited}, reopened {reopened}");
        assert_eq!([copied, edited, reopened], [29.; 3]);
    }
}

#[test]
fn name_qualifier() {
    let results = [false, true].map(|rename| [false, true].map(|on_second| {
        let (host, first) = blank();
        let port = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
        let mut edit = edits(&host, &port);
        let put = |s: Sheet, row, col, text: &str| Change::Model(ModelChange::Enter {
            at: Key(s.0, s.1, row, col), text: text.into(), over: false,
        });
        let define = |scope, formula: &str| Change::Model(ModelChange::Name {
            scope, change: NameChange::Define { name: "Robins".into(), formula: formula.into(), comment: None },
        });
        edit(vec![Change::Model(ModelChange::InsertWorksheetAfter { after: first })]).unwrap();
        let second = host.read_session(|b| Sheet::of(b.host().sheets()[1].id())).unwrap();
        edit(vec![put(first, 1, 1, "11"), put(first, 2, 1, "29")]).unwrap();
        edit(vec![define(NameScope::Workbook, "=Sheet1!$A$1")]).unwrap();
        edit(vec![put(second, 1, 2, "=Sheet1!Robins")]).unwrap();
        let read = |h: &SkinHost| h.read_session(|b| {
            let at = CellKey::new(b.host().sheets()[1].id(), 1, 2).unwrap();
            (b.host().shown_formula(at).unwrap(), calculated(b, at))
        }).unwrap();
        let before = read(&host);
        // Excel 16.0.20729 holds it as the workbook's name from the entry on (set 32).
        assert!(before.0.ends_with("!Robins") && before.0 != "=Sheet1!Robins" && before.1 == 11., "{before:?}");
        let run = |op| { port.run(op).unwrap(); while host.advance() {} };
        if rename {
            for (name, to) in [("Robins", "ROBINS"), ("ROBINS", "Robins")] {
                edit(vec![Change::Model(ModelChange::Name {
                    scope: NameScope::Workbook, change: NameChange::Rename { name: name.into(), to: to.into() },
                })]).unwrap();
                assert_eq!(read(&host).1, 11.);
            }
        }
        let prior = read(&host);
        let scope = NameScope::Sheet(if on_second { second } else { first });
        edit(vec![define(scope, "=Sheet1!$A$2")]).unwrap();
        let live = read(&host);
        run(Operation::Undo);
        assert_eq!(read(&host), prior);
        run(Operation::Redo);
        assert_eq!(read(&host), live);
        edit(vec![put(first, 2, 1, "47")]).unwrap();
        run(Operation::CalculateFull);
        let opened = read(&reopen_survey(&host));
        assert_eq!(opened, read(&host));
        println!("Case changed and restored: {rename}, local on Sheet2: {on_second}, before {prior:?}, local {live:?}, reopened {opened:?}");
        if rename {
            edit(vec![put(second, 1, 2, "=Sheet1!Robins")]).unwrap();
            assert_eq!(read(&reopen_survey(&host)).1, if on_second { 11. } else { 47. });
        }
        (live.1, opened.1)
    }));
    assert_eq!(results[0], [(11., 11.); 2]);
    assert_eq!(results[1], results[0]);
}

fn table_scope_trial(copy: bool) {
    let (h, s) = blank();
    let p = h.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    let mut edit = edits(&h, &p);
    let at = |r, c| Key(s.0, s.1, r, c);
    let put = |at, text: &str| Change::Model(ModelChange::Enter { at, text: text.into(), over: false });
    let rename = |name: &str| Change::Model(ModelChange::ChangeTable {
        at: at(2, 3), change: TableEdit::Rename(name.into()),
    });
    edit(vec![put(at(1, 3), "Count"), put(at(2, 3), "7"), put(at(3, 3), "22")]).unwrap();
    edit(vec![Change::Model(ModelChange::CreateTable {
        selected: Area(at(1, 3), at(3, 3)), headers: true, style: None, name: Some("Birds".into()),
    })]).unwrap();
    let local = if copy { "Birds3" } else { "Finch" };
    let formula = |source| format!("=LET({local},11,Birds,SUM({source}),Birds+{local})");
    edit(vec![put(at(1, 5), &formula("Birds")), put(at(2, 5), &formula("Birds[]"))]).unwrap();
    let read = |host: &SkinHost, index: usize| host.read_session(|b| {
        let id = b.host().sheets()[index].id();
        let table = b.host().model().definitions().tables().iter().find(|t| t.sheet == id).unwrap();
        [1, 2].map(|r| {
            let key = CellKey::new(id, r, 5).unwrap();
            let value = calculated(b, key);
            println!("{} E{r}: {} gives {value}", table.display_name, b.host().shown_formula(key).unwrap());
            value
        })
    }).unwrap();
    let run = |op| { p.run(op).unwrap(); while h.advance() {} };
    assert_eq!(read(&h, 0), [40., 40.]);
    let target = usize::from(copy);
    edit(vec![if copy { Change::Model(ModelChange::CopySheet { sheet: s, before: None }) } else { rename(local) }]).unwrap();
    let renamed = read(&h, target);
    run(Operation::Undo);
    assert_eq!(read(&h, 0), [40., 40.]);
    run(Operation::Redo);
    assert_eq!(read(&h, target), renamed);
    let sheet = h.read_session(|b| {
        let id = b.host().sheets()[target].id();
        let table = b.host().model().definitions().tables().iter().find(|t| t.sheet == id).unwrap();
        if copy { assert_ne!(table.display_name, "Birds"); } else { assert_eq!(table.display_name, local); }
        Sheet::of(id)
    }).unwrap();
    edit(vec![put(Key(sheet.0, sheet.1, 2, 3), "15")]).unwrap();
    run(Operation::CalculateFull);
    let edited = read(&h, target);
    let back = reopen_survey(&h);
    assert_eq!(read(&back, target), edited);
    if copy {
        assert_eq!(read(&back, 0), [40., 40.]);
    } else {
        edit(vec![rename("Birds")]).unwrap();
        assert_eq!(read(&reopen_survey(&h), 0), edited);
    }
    assert_eq!([renamed, edited], [[40., 40.], [48., 48.]]);
}

fn saving_counts(filter: bool) {
    use calc_host::{CalcMode, ProjectedValue, ProjectionRequest, SpreadsheetFormat};

    let classic = |h: &SkinHost| h.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    let (start, s) = blank();
    let port = classic(&start);
    let mut edit = edits(&start, &port);
    let put = |r, c, text: &str| Change::Model(ModelChange::Enter {
        at: Key(s.0, s.1, r, c), text: text.into(), over: false,
    });
    let (formula, before) = if filter {
        edit(vec![put(1, 3, "7"), put(1, 4, "Bird"), put(1, 5, "Seen"), put(2, 4, "Robin"),
            put(2, 5, "11"), put(3, 4, "Wren"), put(3, 5, "29")]).unwrap();
        edit(vec![Change::Model(ModelChange::ToggleAutoFilter {
            selected: Area(Key(s.0, s.1, 1, 4), Key(s.0, s.1, 3, 5)),
        })]).unwrap();
        ("=SUBTOTAL(9,E$2:E$3)", 40.)
    } else {
        edit(vec![put(1, 1, "11"), put(2, 1, "29"), put(1, 3, "7")]).unwrap();
        edit(vec![Change::Model(ModelChange::Name {
            scope: NameScope::Workbook,
            change: NameChange::Define { name: "Birds".into(), formula: "=Sheet1!$A$1".into(), comment: None },
        })]).unwrap();
        ("=Birds", 11.)
    };
    edit((1..=65).map(|r| put(r, 2, formula)).collect()).unwrap();
    let mut base = Vec::new();
    start.with_session(SelectionCause::Open, |b| b.save_copy(&Default::default(), &mut base).unwrap());

    let mut old = Vec::new();
    for extra in [true, false] {
        let window = WireSession::open_blank(Default::default()).unwrap();
        let host = window.host();
        host.follow_active_workbook();
        let p = classic(host);
        p.welcome().unwrap();
        let open = WorkbookRequest::Open { name: "Survey.xlsx".into() };
        let reply = p.handle(Packet { envelope: Envelope::new(1, Message::WorkbookRequest(open)), bytes: Some(base.clone()) });
        assert!(matches!(reply.envelope.message, Message::WorkbookReply(WorkbookReply::Stamp(_))));
        host.set_file_location("Survey.xlsx".into());
        settle(&window);
        let sheet = host.read_session(|b| b.host().sheets()[0].id()).unwrap();
        let cells = (1..=65).map(|r| CellKey::new(sheet, r, 2).unwrap()).collect::<Vec<_>>();
        let s = Sheet::of(sheet);
        if extra {
            edits(host, &p)(vec![Change::Model(ModelChange::Enter {
                at: Key(s.0, s.1, 1, 3), text: "13".into(), over: false,
            })]).unwrap();
        }
        host.read_session(|b| {
            assert_eq!(b.calc_mode(), CalcMode::Automatic);
            for &at in &cells { assert_eq!(calculated(b, at), before); }
        }).unwrap();
        let change = if filter {
            ModelChange::SetColumnFilter {
                at: Key(s.0, s.1, 1, 4), values: vec!["Wren".into()], blank: false, clear: false,
            }
        } else {
            ModelChange::Name {
                scope: NameScope::Workbook,
                change: NameChange::SetFormula { name: "Birds".into(), formula: "=Sheet1!$A$2".into(), comment: None },
            }
        };
        let stamp = p.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
        // Do not advance the second calculation turn before Save.
        p.commit(Batch {
            id: "2".into(), workbook: Some(stamp.workbook), base: Some(stamp.model),
            expects: vec![], selection_seq: None, label: None,
            changes: vec![Change::Model(change)],
        }).unwrap();
        assert!(host.has_pending_calculation());
        host.read_session(|b| {
            let page = calc_host::project(b.host(), &ProjectionRequest { cells: cells.clone() }).unwrap();
            assert!(page.cells().iter().all(|c| matches!(c.value(), ProjectedValue::Stale(_))));
        }).unwrap();
        let save = || {
            let mut bytes = Vec::new();
            assert!(host.save_as("Survey.xlsx", SpreadsheetFormat::Xlsx, |data| {
                bytes = data.to_vec(); Ok(())
            }).unwrap());
            let mut b = HostSession::open(Arc::new(MemorySource::new(bytes)), &Default::default(), Default::default()).unwrap();
            let id = b.host().sheets()[0].id();
            let sheet = b.host().loaded().sheet(id).unwrap();
            let saved = (1..=65).map(|r| {
                sheet.formula(r, 2).unwrap().cache().map(|c| c.value().to_value().as_number().unwrap())
            }).collect::<Vec<_>>();
            assert!(b.dispatch(calc_host::SkinIntent::Rebuild).accepted());
            while b.has_pending_calculation() { b.advance_calculation(); }
            for r in 1..=65 { assert_eq!(calculated(&b, CellKey::new(id, r, 2).unwrap()), 29.); }
            saved
        };
        let first = save();
        settle(&window);
        host.read_session(|b| for &at in &cells { assert_eq!(calculated(b, at), 29.); }).unwrap();
        let stale = first.iter().filter(|v| v.is_some_and(|x| x != 29.)).count();
        println!("C1 changed: {extra}, first save: {stale} old, {} absent, now unsaved: {}",
            first.iter().filter(|v| v.is_none()).count(), host.file().unwrap().unsaved);
        assert_eq!(save(), vec![Some(29.); 65]);
        old.push(stale);
    }
    assert_eq!(old, [0, 0]);
}

#[test]
fn let_workbook_name() {
    use calc_host::{ProjectedValue, ProjectionRequest};

    let mut results = Vec::new();
    for route in ["entry", "apply", "rename"] {
        let (host, sheet) = blank();
        let port = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
        let mut edit = edits(&host, &port);
        let at = |col| Key(sheet.0, sheet.1, 1, col);
        let put = |col, text: &str| Change::Model(ModelChange::Enter { at: at(col), text: text.into(), over: false });
        let name = |change| Change::Model(ModelChange::Name { scope: NameScope::Workbook, change });
        let (defined, target) = match route {
            "entry" => ("Größe", "GRÖSSE"),
            "apply" => ("GRÖSSE", "A1"),
            _ => ("Seen", "Seen"),
        };
        edit(vec![put(1, "99")]).unwrap();
        edit(vec![name(NameChange::Define {
            name: defined.into(), formula: if route == "entry" { "=99" } else { "=Sheet1!$A$1" }.into(), comment: None,
        })]).unwrap();
        edit(vec![
            put(2, &format!("=LET(Größe,21,{target}*2)")),
            put(3, &format!("=IFERROR(LET(Größe,2,{target}*Größe),0)")),
            put(4, &format!("={defined}*2")),
            put(5, "=LET(Größe,21,GRÖßE*2)"),
            put(6, &format!("=LET(Größe,21,Sheet1!{defined}*2)")),
        ]).unwrap();
        let read = |h: &SkinHost, expected| h.read_session(|b| {
            let cell = |col| CellKey::new(b.host().sheets()[0].id(), 1, col).unwrap();
            assert_eq!(calculated(b, cell(4)), expected);
            assert_eq!(calculated(b, cell(5)), 42.);
            assert_eq!(calculated(b, cell(6)), expected);
            let page = calc_host::project(b.host(), &ProjectionRequest { cells: vec![cell(2)] }).unwrap();
            let ProjectedValue::Calculated { value, .. } = page.cells()[0].value() else { panic!("no fresh answer") };
            (b.host().shown_formula(cell(2)).unwrap(), value.as_number(), value.as_error(), calculated(b, cell(3)))
        }).unwrap();
        let before = read(&host, 198.);
        let run = |op| { port.run(op).unwrap(); while host.advance() {} };
        if route != "entry" {
            assert_eq!((before.1, before.2, before.3), (Some(198.), None, 198.));
            let change = if route == "apply" {
                Change::Model(ModelChange::ApplyNames {
                    areas: vec![Area(at(2), at(3))], names: vec!["GRÖSSE".into()], absolute_only: false,
                })
            } else {
                name(NameChange::Rename { name: "Seen".into(), to: "GRÖSSE".into() })
            };
            edit(vec![change]).unwrap();
            let changed = read(&host, 198.);
            run(Operation::Undo);
            assert_eq!(read(&host, 198.), before);
            run(Operation::Redo);
            assert_eq!(read(&host, 198.), changed);
        }
        let live = read(&host, 198.);
        let expected = if route == "entry" { 198. } else { 94. };
        edit(vec![put(1, "47")]).unwrap();
        run(Operation::CalculateFull);
        let opened = read(&reopen_survey(&host), expected);
        assert_eq!(opened, read(&host, expected));
        println!("{route}: before {before:?}, now {live:?}, reopened {opened:?}, expected {expected}");
        results.push((live.1, live.3, opened.1, opened.3));
    }
    assert_eq!(results, [198., 94., 94.].map(|n| (Some(198.), 198., Some(n), n)));
}

#[test]
fn formula_bar_text() {
    use calc_host::{ProjectedValue, ProjectionRequest};
    let file = "Birds.xlsx";
    let open = |data| {
        let mut b = HostSession::open_named(Arc::new(MemorySource::new(data)), &Default::default(), Default::default(), file).unwrap();
        assert!(b.dispatch(calc_host::SkinIntent::Rebuild).accepted());
        while b.has_pending_calculation() { b.advance_calculation(); }
        SkinHost::new(b)
    };
    let h = open(blank_package());
    let p = h.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    let mut edit = edits(&h, &p);
    let sheet = h.read_session(|b| Sheet::of(b.host().sheets()[0].id())).unwrap();
    let put = |r, c, text: &str| Change::Model(ModelChange::Enter {
        at: Key(sheet.0, sheet.1, r, c), text: text.into(), over: false,
    });
    edit(vec![put(1, 1, "11")]).unwrap();
    edit(vec![Change::Model(ModelChange::Name {
        scope: NameScope::Workbook,
        change: NameChange::Define { name: "Robins".into(), formula: "=Sheet1!$A$1".into(), comment: None },
    })]).unwrap();
    edit(vec![put(1, 2, "=Robins"), put(2, 2, "=Sheet1!Robins")]).unwrap();
    let bar = |host: &SkinHost, r| host.read_session(|b| {
        b.host().shown_formula(CellKey::new(b.host().sheets()[0].id(), r, 2).unwrap()).unwrap()
    }).unwrap();
    for r in 1..=2 {
        let shown = bar(&h, r);
        edit(vec![put(r, 3, &format!("=FORMULATEXT(B{r})")),
            put(r, 4, &format!("=IF(EXACT(C{r},\"{shown}\"),B{r},0)"))]).unwrap();
    }
    let read = |host: &SkinHost, expected| [1, 2].map(|r| {
        let shown = bar(host, r);
        host.read_session(|b| {
            let cell = |c| CellKey::new(b.host().sheets()[0].id(), r, c).unwrap();
            assert_eq!(calculated(b, cell(2)), expected);
            let page = calc_host::project(b.host(), &ProjectionRequest { cells: vec![cell(3)] }).unwrap();
            let ProjectedValue::Calculated { value, .. } = page.cells()[0].value() else { panic!("no fresh text") };
            let text = value.as_text().unwrap().to_string_lossy();
            let audit = calculated(b, cell(4));
            println!("B{r}: bar {shown}, FORMULATEXT {text}, result {expected}, audit {audit}");
            (shown, text, audit)
        }).unwrap()
    });
    let before = read(&h, 11.);
    edit(vec![put(1, 1, "47")]).unwrap();
    let live = read(&h, 47.);
    p.run(Operation::Undo).unwrap(); while h.advance() {}
    assert_eq!(read(&h, 11.), before);
    p.run(Operation::Redo).unwrap(); while h.advance() {}
    assert_eq!(read(&h, 47.), live);
    let mut bytes = Vec::new();
    assert!(h.save_as(file, calc_host::SpreadsheetFormat::Xlsx, |data| { bytes = data.to_vec(); Ok(()) }).unwrap());
    assert_eq!(read(&open(bytes), 47.), live);
    for (rows, value) in [(before, 11.), (live, 47.)] {
        for (shown, text, audit) in rows { assert_eq!((text, audit), (shown, value)); }
    }
}

#[test]
fn table_scope() {
    table_scope_trial(false);
}

#[test]
fn copied_table_scope() {
    table_scope_trial(true);
}

#[test]
fn copied_table_address() {
    let mut results = Vec::new();
    for name in ["K_", "K"] {
        for remove in [true, false] {
            let (h, s) = blank();
            let p = h.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
            let mut edit = edits(&h, &p);
            let at = |r, c| Key(s.0, s.1, r, c);
            let put = |r, c, text: &str| Change::Model(ModelChange::Enter { at: at(r, c), text: text.into(), over: false });
            let run = |op| { p.run(op).unwrap(); while h.advance() {} };
            let read = |host: &SkinHost, expected| host.read_session(|b| {
                let key = |r| CellKey::new(b.host().sheets()[0].id(), r, 7).unwrap();
                assert_eq!(calculated(b, key(2)), expected);
                let value = calculated(b, key(1));
                if let Some(copy) = b.host().model().definitions().tables().get(1).filter(|table| table.display_name != "Robins") {
                    // Excel 16.0.20729, set 33.
                    let named = format!("{name}_3");
                    assert_eq!([&copy.name, &copy.display_name], [&named; 2]);
                }
                println!("{name} delete={remove}: {} gives {value}, fixed reference gives {expected}", b.host().shown_formula(key(1)).unwrap());
                value
            }).unwrap();
            edit(vec![put(1, 1, "Count"), put(2, 1, "11"), put(3, 11, "47"),
                      put(1, 7, "=IFERROR(K3,0)"), put(2, 7, "=IFERROR($K$3,0)")]).unwrap();
            let from = Area(at(1, 1), at(2, 1));
            edit(vec![Change::Model(ModelChange::CreateTable {
                selected: from, headers: true, style: None, name: Some(name.into()),
            })]).unwrap();
            assert_eq!(read(&h, 47.), 47.);
            let change = if remove {
                edit(vec![Change::Model(ModelChange::CopySheet { sheet: s, before: None })]).unwrap();
                let copy = h.read_session(|b| Sheet::of(b.host().sheets()[1].id())).unwrap();
                ModelChange::DeleteSheet { sheet: copy, confirmed: true }
            } else {
                let workbook = p.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp.workbook;
                p.run(Operation::CopyCells { workbook, copy: 1, from }).unwrap();
                edit(vec![Change::Model(ModelChange::PasteCopied {
                    copy: 1, to: Area(at(1, 4), at(1, 4)),
                    contents: PasteContents::Special { part: PastePart::All, transpose: false, skip_blanks: false, arithmetic: None },
                })]).unwrap();
                ModelChange::ChangeTable { at: at(2, 4), change: TableEdit::Rename("Robins".into()) }
            };
            assert_eq!(read(&h, 47.), 47.);
            edit(vec![Change::Model(change)]).unwrap();
            let changed = read(&h, 47.);
            run(Operation::Undo);
            assert_eq!(read(&h, 47.), 47.);
            run(Operation::Redo);
            assert_eq!(read(&h, 47.), changed);
            if !remove { edit(vec![put(2, 4, "29")]).unwrap(); }
            let copied = read(&h, 47.);
            edit(vec![put(3, 11, "53")]).unwrap();
            run(Operation::CalculateFull);
            let last = read(&h, 53.);
            assert_eq!(read(&reopen_survey(&h), 53.), last);
            results.push([changed, copied, last]);
        }
    }
    assert_eq!(results, [[47., 47., 53.]; 4]);
}

#[test]
fn saving_birds() {
    saving_counts(false);
}

#[test]
fn saving_subtotals() {
    saving_counts(true);
}

#[test]
fn reapply_shorter_list() {
    use calc_skin::query::Query;
    let connect = |h: &SkinHost| h.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    let mut results = Vec::new();
    for route in ["fresh", "reopen after shrinking", "reopen before shrinking"] {
        let (start, s) = blank();
        let at = |r, c| Key(s.0, s.1, r, c);
        let put = |r, c, text: &str| Change::Model(ModelChange::Enter { at: at(r, c), text: text.into(), over: false });
        let read = |h: &SkinHost| h.read_session(|b| {
            let id = b.host().sheets()[0].id();
            let hidden = &b.host().model().definitions().auto_filter(id).unwrap().filtered_rows;
            let values = [5, 6, 7].map(|c| calculated(b, CellKey::new(id, 1, c).unwrap()));
            (hidden.iter().copied().collect::<Vec<_>>(), values)
        }).unwrap();
        {
            let port = connect(&start);
            let mut edit = edits(&start, &port);
            edit(vec![put(1, 1, "Site"), put(1, 2, "Birds"), put(2, 2, "11"), put(3, 2, "29"),
                put(1, 4, "2"), put(2, 1, "=SEQUENCE(D1,1,3-D1)"), put(1, 5, "=SUBTOTAL(109,B2:B3)"),
                put(1, 6, "=COUNTBLANK(A2:A3)"), put(1, 7, "=SUMIF(A2:A3,2,B2:B3)")]).unwrap();
            edit(vec![Change::Model(ModelChange::ToggleAutoFilter { selected: Area(at(1, 1), at(3, 2)) })]).unwrap();
            edit(vec![Change::Model(ModelChange::SetColumnFilter {
                at: at(1, 1), values: vec!["2".into()], blank: false, clear: false,
            })]).unwrap();
        }
        let h = if route == "fresh" { start } else { reopen_survey(&start) };
        assert_eq!(read(&h), (vec![2], [29., 0., 29.]));
        edits(&h, &connect(&h))(vec![put(1, 4, "1")]).unwrap();
        let h = if route == "reopen after shrinking" { reopen_survey(&h) } else { h };
        let p = connect(&h);
        let run = |op| { p.run(op).unwrap(); while h.advance() {} };
        run(Operation::CalculateFull);
        let before = read(&h);
        assert_eq!(before, (vec![2], [29., 1., 11.]));
        let q = query::ColumnEntries { at: at(1, 1), use_validation: true };
        let choices = p.ask(q.request(), BUDGET).map(|reply| {
            let menu = query::ColumnEntries::decode(reply).unwrap().body.filter.unwrap();
            (menu.values, menu.blank)
        });
        let apply = || vec![Change::Model(ModelChange::ReapplyFilter { at: at(1, 1) })];
        let result = edits(&h, &p)(apply());
        let live = read(&h);
        if result.is_ok() {
            run(Operation::Undo);
            assert_eq!(read(&h), before);
            run(Operation::Redo);
            assert_eq!(read(&h), live);
        }
        let back = reopen_survey(&h);
        assert_eq!(read(&back), live);
        edits(&back, &connect(&back))(apply()).unwrap();
        assert_eq!(read(&back), (vec![3], [11., 1., 11.]));
        println!("{route}: choices {choices:?}, Reapply {result:?}, hidden rows and counts {live:?}, retry {:?}", read(&back));
        results.push((choices.ok(), result.is_ok(), live));
    }
    let choices = Some((vec![("2".into(), true)], Some(false)));
    assert_eq!(results, vec![(choices, true, (vec![3], [11., 1., 11.])); 3]);
}

/// Excel 16.0.20729 (set 33) saves the old values of a Manual workbook that isn't calculated before the save, each
/// formula marked with `ca`.
#[test]
fn a_manual_save_keeps_the_old_results_and_marks_them() {
    let (start, s) = blank();
    let port = start.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    let put = |r, c, text: &str| Change::Model(ModelChange::Enter { at: Key(s.0, s.1, r, c), text: text.into(), over: false });
    let mut edit = edits(&start, &port);
    edit(vec![put(1, 1, "11"), put(2, 1, "29")]).unwrap();
    edit(vec![Change::Model(ModelChange::Name {
        scope: NameScope::Workbook,
        change: NameChange::Define { name: "Birds".into(), formula: "=Sheet1!$A$1".into(), comment: None },
    })]).unwrap();
    edit((1..=65).map(|r| put(r, 2, "=Birds")).collect()).unwrap();
    let host = reopen_survey(&start);
    host.with_session(SelectionCause::Open, |b| {
        assert!(b.dispatch(calc_host::SkinIntent::SetCalcMode(calc_host::CalcMode::Manual)).accepted());
        assert!(b.dispatch(calc_host::SkinIntent::SetCalculateBeforeSave(false)).accepted());
    });
    let port = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    edits(&host, &port)(vec![Change::Model(ModelChange::Name {
        scope: NameScope::Workbook,
        change: NameChange::SetFormula { name: "Birds".into(), formula: "=Sheet1!$A$2".into(), comment: None },
    })]).unwrap();
    let mut bytes = Vec::new();
    host.with_session(SelectionCause::Open, |b| b.save_copy(&Default::default(), &mut bytes).unwrap());
    let book = HostSession::open(Arc::new(MemorySource::new(bytes)), &Default::default(), Default::default()).unwrap();
    let sheet = book.host().loaded().sheet(book.host().sheets()[0].id()).unwrap();
    for r in 1..=65 {
        assert_eq!(sheet.formula(r, 2).unwrap().cache().and_then(|c| c.value().to_value().as_number()), Some(11.), "B{r}");
        assert!(sheet.calculates_always(r, 2), "B{r}");
    }
}

/// With a tab that has the file's name and its own Robins, FORMULATEXT gives Excel's text (16.0.20729, set 33), and the
/// formula bar one that reads back as the workbook's name.
#[test]
fn a_tab_with_the_files_name_keeps_the_workbooks_name_apart() {
    let mut b = HostSession::open_named(Arc::new(MemorySource::new(blank_package())), &Default::default(), Default::default(), "Birds.xlsx").unwrap();
    assert!(b.dispatch(calc_host::SkinIntent::Rebuild).accepted());
    let host = SkinHost::new(b);
    let port = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    let mut edit = edits(&host, &port);
    let sheet = |n: usize| host.read_session(|b| Sheet::of(b.host().sheets()[n].id())).unwrap();
    let first = sheet(0);
    let put = |r, c, text: &str| Change::Model(ModelChange::Enter { at: Key(first.0, first.1, r, c), text: text.into(), over: false });
    edit(vec![Change::Model(ModelChange::InsertWorksheetAfter { after: first })]).unwrap();
    let second = sheet(1);
    edit(vec![Change::Model(ModelChange::RenameSheet { sheet: second, name: "Birds.xlsx".into() })]).unwrap();
    edit(vec![put(1, 1, "11"), put(2, 1, "29")]).unwrap();
    for (scope, row) in [(NameScope::Workbook, 1), (NameScope::Sheet(second), 2)] {
        edit(vec![Change::Model(ModelChange::Name { scope, change: NameChange::Define {
            name: "Robins".into(), formula: format!("=Sheet1!$A${row}"), comment: None,
        } })]).unwrap();
    }
    edit(vec![put(1, 2, "=Sheet1!Robins"), put(2, 2, "=Birds.xlsx!Robins")]).unwrap();
    edit(vec![put(1, 3, "=N(FORMULATEXT(B1)=\"=Birds.xlsx!Robins\")"), put(2, 3, "=N(FORMULATEXT(B2)=\"=Birds.xlsx!Robins\")")]).unwrap();
    host.read_session(|b| {
        let at = |r, c| CellKey::new(b.host().sheets()[0].id(), r, c).unwrap();
        assert_eq!([b.host().shown_formula(at(1, 2)).unwrap(), b.host().shown_formula(at(2, 2)).unwrap()], ["=[0]!Robins", "=Birds.xlsx!Robins"]);
        assert_eq!([(1, 2), (2, 2), (1, 3), (2, 3)].map(|(r, c)| calculated(b, at(r, c))), [11., 29., 1., 1.]);
    }).unwrap();
}

#[test]
fn resize_count() {
    let mut results = Vec::new();
    for heading_first in [false, true] {
        let (h, s) = blank();
        let p = h.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
        let mut edit = edits(&h, &p);
        let at = |r, c| Key(s.0, s.1, r, c);
        let put = |r, c, text: &str| Change::Model(ModelChange::Enter { at: at(r, c), text: text.into(), over: false });
        let resize = |last| Change::Model(ModelChange::ChangeTable {
            at: at(2, 1), change: TableEdit::Resize(Area(at(1, 1), at(2, last))),
        });
        let run = |op| { p.run(op).unwrap(); while h.advance() {} };
        let read = |host: &SkinHost, wide, expected| host.read_session(|b| {
            let table = &b.host().model().definitions().tables()[0];
            assert_eq!(table.columns, if wide { vec!["Count", "Count "] } else { vec!["Count"] });
            let key = |r| CellKey::new(b.host().sheets()[0].id(), r, 6).unwrap();
            assert_eq!(calculated(b, key(2)), expected);
            let value = calculated(b, key(1));
            println!("heading first={heading_first}, wide={wide}: {} gives {value}, Count gives {expected}", b.host().shown_formula(key(1)).unwrap());
            value
        }).unwrap();
        edit(vec![put(1, 1, "Count"), put(1, 2, "Other"), put(2, 1, "11"), put(2, 2, "29")]).unwrap();
        edit(vec![Change::Model(ModelChange::CreateTable {
            selected: Area(at(1, 1), at(2, 1)), headers: true, style: None, name: Some("Birds".into()),
        })]).unwrap();
        edit(vec![put(1, 6, "=IFERROR(SUM(Birds[Count ]),0)"), put(2, 6, "=SUM(Birds[Count])")]).unwrap();
        assert_eq!(read(&h, false, 11.), 11.);
        let heading = put(1, 2, "Count ");
        for change in if heading_first { [heading, resize(2)] } else { [resize(2), heading] } {
            edit(vec![change]).unwrap();
        }
        let joined = read(&h, true, 11.);
        edit(vec![resize(1)]).unwrap();
        let restored = read(&h, false, 11.);
        run(Operation::Undo);
        assert_eq!(read(&h, true, 11.), joined);
        run(Operation::Redo);
        assert_eq!(read(&h, false, 11.), restored);
        edit(vec![put(2, 1, "47")]).unwrap();
        run(Operation::CalculateFull);
        let last = read(&h, false, 47.);
        assert_eq!(read(&reopen_survey(&h), false, 47.), last);
        results.push([joined, restored, last]);
    }
    assert_eq!(results, [[11., 11., 47.]; 2]);
}

#[test]
fn resize_count_column() {
    let mut results = Vec::new();
    for field in ["Count", "Count "] {
        let (h, s) = blank();
        let p = h.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
        let mut edit = edits(&h, &p);
        let at = |r, c| Key(s.0, s.1, r, c);
        let put = |r, c, text: &str| Change::Model(ModelChange::Enter { at: at(r, c), text: text.into(), over: false });
        let read = |host: &SkinHost, r| host.read_session(|b| {
            let key = CellKey::new(b.host().sheets()[0].id(), r, 2).unwrap();
            let count = calculated(b, key);
            println!("B{r}: {} gives {count}", b.host().shown_formula(key).unwrap());
            count
        }).unwrap();
        edit(vec![put(1, 1, "Count"), put(1, 2, "Double"), put(1, 3, "Count "), put(2, 1, "11"), put(2, 3, "29")]).unwrap();
        edit(vec![Change::Model(ModelChange::CreateTable {
            selected: Area(at(1, 1), at(2, 2)), headers: true, style: None, name: Some("Birds".into()),
        })]).unwrap();
        edit(vec![put(2, 2, &format!("=IFERROR(Birds[[#This Row],[{field}]]*2,0)"))]).unwrap();
        assert_eq!(read(&h, 2), 22.);
        for last in [3, 2] {
            edit(vec![Change::Model(ModelChange::ChangeTable {
                at: at(2, 1), change: TableEdit::Resize(Area(at(1, 1), at(2, last))),
            })]).unwrap();
        }
        let back = reopen_survey(&h);
        let sheet = back.read_session(|b| Sheet::of(b.host().sheets()[0].id())).unwrap();
        let port = back.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
        edits(&back, &port)(vec![Change::Model(ModelChange::Enter {
            at: Key(sheet.0, sheet.1, 3, 1), text: "47".into(), over: false,
        })]).unwrap();
        let pair = [read(&back, 2), read(&back, 3)];
        let again = reopen_survey(&back);
        assert_eq!([read(&again, 2), read(&again, 3)], pair);
        results.push(pair);
    }
    assert_eq!(results, [[22., 94.]; 2]);
}

#[test]
fn total_heading() {
    let mut results = Vec::new();
    for hide in [true, false] {
        let (h, s) = blank();
        let p = h.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
        let mut edit = edits(&h, &p);
        let at = |r, c| Key(s.0, s.1, r, c);
        let put = |r, c, text: &str| Change::Model(ModelChange::Enter { at: at(r, c), text: text.into(), over: false });
        let show = |on| Change::Model(ModelChange::ChangeTable {
            at: at(2, 1), change: TableEdit::Set { option: TableOption::TotalRow, on },
        });
        let run = |op| { p.run(op).unwrap(); while h.advance() {} };
        let read = |host: &SkinHost, heading: &str, expected| host.read_session(|b| {
            let table = &b.host().model().definitions().tables()[0];
            assert_eq!(table.columns, ["Count ", heading]);
            let cell = |r, c| CellKey::new(b.host().sheets()[0].id(), r, c).unwrap();
            assert_eq!(calculated(b, cell(1, 6)), expected);
            assert_eq!(calculated(b, cell(3, 2)), expected);
            let value = calculated(b, cell(3, 1));
            println!("Hidden during rename: {hide}, B1={heading}, A3: {} gives {value}, B3 and F1 give {expected}",
                b.host().shown_formula(cell(3, 1)).unwrap());
            value
        }).unwrap();
        edit(vec![put(1, 1, "Count "), put(1, 2, "Robin"), put(2, 1, "11"), put(2, 2, "29")]).unwrap();
        edit(vec![Change::Model(ModelChange::CreateTable {
            selected: Area(at(1, 1), at(2, 2)), headers: true, style: None, name: Some("Birds".into()),
        })]).unwrap();
        edit(vec![show(true)]).unwrap();
        let formula = "=SUBTOTAL(109,Birds[Robin])";
        edit(vec![put(3, 1, formula), put(1, 6, formula)]).unwrap();
        assert_eq!(read(&h, "Robin", 29.), 29.);
        if hide { edit(vec![show(false)]).unwrap(); }
        edit(vec![put(1, 2, "Count")]).unwrap();
        if hide { edit(vec![show(true)]).unwrap(); }
        let renamed = read(&h, "Count", 29.);
        if !hide {
            run(Operation::Undo);
            assert_eq!(read(&h, "Robin", 29.), 29.);
            run(Operation::Redo);
            assert_eq!(read(&h, "Count", 29.), renamed);
        }
        edit(vec![put(1, 2, "Robin")]).unwrap();
        let restored = read(&h, "Robin", 29.);
        edit(vec![put(2, 2, "47")]).unwrap();
        run(Operation::CalculateFull);
        let last = read(&h, "Robin", 47.);
        assert_eq!(read(&reopen_survey(&h), "Robin", 47.), last);
        results.push([renamed, restored, last]);
    }
    assert_eq!(results, [[29., 29., 47.]; 2]);
}

#[test]
fn saved_file_name() {
    use calc_host::{CalcMode, ProjectedValue, ProjectionRequest, SpreadsheetFormat};
    let [window] = open_books([("Birds.xlsx", blank_package())]);
    let h = window.host();
    h.set_file_location("Birds.xlsx".into());
    settle(&window);
    let p = h.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    let mut edit = edits(h, &p);
    let s = h.read_session(|b| Sheet::of(b.host().sheets()[0].id())).unwrap();
    let put = |c, text: &str| Change::Model(ModelChange::Enter {
        at: Key(s.0, s.1, 1, c), text: text.into(), over: false,
    });
    edit(vec![put(1, "11")]).unwrap();
    edit(vec![Change::Model(ModelChange::Name {
        scope: NameScope::Workbook,
        change: NameChange::Define { name: "Robins".into(), formula: "=Sheet1!$A$1".into(), comment: None },
    })]).unwrap();
    edit(vec![put(2, "=Sheet1!Robins"), put(3, "=FORMULATEXT(B1)"),
        put(4, "=IF(EXACT(C1,\"=Wren.xlsx!Robins\"),B1,0)")]).unwrap();
    let read = |b: &HostSession, file: &str, check| {
        assert_eq!(b.calc_mode(), CalcMode::Automatic);
        assert!(!b.has_pending_calculation());
        let key = |c| CellKey::new(b.host().sheets()[0].id(), 1, c).unwrap();
        let text = format!("={file}!Robins");
        assert_eq!(b.host().shown_formula(key(2)).unwrap(), text);
        assert_eq!(calculated(b, key(2)), 11.);
        let page = calc_host::project(b.host(), &ProjectionRequest { cells: vec![key(3)] }).unwrap();
        let ProjectedValue::Calculated { value, .. } = page.cells()[0].value() else { panic!("no fresh text") };
        assert_eq!(value.as_text().unwrap().to_string_lossy(), text);
        assert_eq!(calculated(b, key(4)), check);
    };
    let save = |file: &str, check| {
        let mut bytes = Vec::new();
        assert!(h.save_as(file, SpreadsheetFormat::Xlsx, |data| { bytes = data.to_vec(); Ok(()) }).unwrap());
        settle(&window);
        assert!(!h.file().unwrap().unsaved);
        h.read_session(|b| read(b, file, check)).unwrap();
        let mut b = HostSession::open_named(Arc::new(MemorySource::new(bytes)), &Default::default(), Default::default(), file).unwrap();
        let sheet = b.host().loaded().sheet(b.host().sheets()[0].id()).unwrap();
        let saved = |c| sheet.formula(1, c).unwrap().cache().map(|v| v.value().to_value());
        let text = saved(3).map(|v| v.as_text().unwrap().to_string_lossy());
        let number = saved(4).map(|v| v.as_number().unwrap());
        println!("{file}: live D1 {check}, saved C1 {text:?}, D1 {number:?}");
        assert!(b.dispatch(calc_host::SkinIntent::Rebuild).accepted());
        while b.has_pending_calculation() { b.advance_calculation(); }
        read(&b, file, check);
        (text, number)
    };
    assert_eq!(save("Birds.xlsx", 0.), (Some("=Birds.xlsx!Robins".into()), Some(0.)));
    let first = save("Wren.xlsx", 11.);
    assert_eq!(save("Wren.xlsx", 11.), (Some("=Wren.xlsx!Robins".into()), Some(11.)));
    assert!(first.0.is_none_or(|text| text == "=Wren.xlsx!Robins") && first.1.is_none_or(|n| n == 11.));
}

#[test]
fn paired_headings() {
    let mut results = Vec::new();
    let want = |n| [n, n, n + 1., n, n + 1.];
    for split in [true, false] {
        let (h, s) = blank();
        let p = h.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
        let mut edit = edits(&h, &p);
        let at = |r, c| Key(s.0, s.1, r, c);
        let put = |r, c, text: &str| Change::Model(ModelChange::Enter { at: at(r, c), text: text.into(), over: false });
        let run = |op| { p.run(op).unwrap(); while h.advance() {} };
        let read = |host: &SkinHost, expected| host.read_session(|b| {
            let value = |r| calculated(b, CellKey::new(b.host().sheets()[0].id(), r, 7).unwrap());
            assert_eq!([value(1), value(3)], [expected; 2]);
            let name = b.host().model().definitions().names().iter().find(|n| n.name == "Flock").unwrap();
            let got = [2, 4, 5, 6, 7].map(value);
            println!("split={split}: G1 and G3 give {expected}, Flock={}, name and arrays {got:?}", name.formula);
            got
        }).unwrap();
        edit(vec![put(1, 1, "Robin"), put(1, 2, "Robin"), put(1, 3, "Finch"),
            put(2, 1, "11"), put(2, 2, "29"), put(2, 3, "47")]).unwrap();
        for (name, left, right) in [("Woods", 1, 1), ("Marsh", 2, 3)] {
            edit(vec![Change::Model(ModelChange::CreateTable {
                selected: Area(at(1, left), at(2, right)), headers: true, style: None, name: Some(name.into()),
            })]).unwrap();
        }
        let formula = "=SUM(Woods[Robin],Marsh[Robin])";
        edit(vec![Change::Model(ModelChange::Name {
            scope: NameScope::Workbook,
            change: NameChange::Define { name: "Flock".into(), formula: formula.into(), comment: None },
        })]).unwrap();
        let array = format!("{formula}+{{0;1}}");
        edit(vec![put(1, 7, formula), put(2, 7, "=Flock"), put(3, 7, "=A2+B2"), put(4, 7, &array)]).unwrap();
        edit(vec![Change::Model(ModelChange::EnterLegacyArray {
            area: Area(at(6, 7), at(7, 7)), text: array,
        })]).unwrap();
        assert_eq!(read(&h, 40.), want(40.));
        let paste = |c, text: &str| Change::Model(ModelChange::PasteText { at: at(1, c), text: text.into() });
        let mut cells = vec![paste(1, "Wren"), paste(2, "Finch"), paste(3, "Robin")];
        if split { edit(vec![cells.remove(0)]).unwrap(); }
        edit(cells).unwrap();
        let pasted = read(&h, 40.);
        run(Operation::Undo);
        assert_eq!(read(&h, 40.), want(40.));
        run(Operation::Redo);
        let redone = read(&h, 40.);
        edit(vec![put(2, 2, "73")]).unwrap();
        run(Operation::CalculateFull);
        results.push([pasted, redone, read(&h, 84.), read(&reopen_survey(&h), 84.)]);
    }
    assert_eq!(results, [[want(40.), want(40.), want(84.), want(84.)]; 2]);
}

/// A Save As whose file can't be written leaves the workbook its name, and the formulas that read it what they gave.
#[test]
fn a_save_that_fails_takes_the_new_name_back() {
    let [window] = open_books([("Birds.xlsx", blank_package())]);
    let h = window.host();
    h.set_file_location("/data/Birds.xlsx".into());
    settle(&window);
    let p = h.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    let s = h.read_session(|b| Sheet::of(b.host().sheets()[0].id())).unwrap();
    let put = |c, text: &str| Change::Model(ModelChange::Enter { at: Key(s.0, s.1, 1, c), text: text.into(), over: false });
    edits(h, &p)(vec![put(1, "=N(ISNUMBER(SEARCH(\"Birds.xlsx\",CELL(\"filename\",A2))))"), put(2, "=A1+1")]).unwrap();
    let read = || h.read_session(|b| [1, 2].map(|c| calculated(b, CellKey::new(b.host().sheets()[0].id(), 1, c).unwrap()))).unwrap();
    assert_eq!(read(), [1., 2.]);
    assert!(h.save_as("/other/Wren.xlsx", calc_host::SpreadsheetFormat::Xlsx, |_| Err("The disk is full.".into())).is_err());
    settle(&window);
    assert_eq!((read(), h.file().unwrap().location.as_deref()), ([1., 2.], Some("/data/Birds.xlsx")));
    assert_eq!(h.file().unwrap().name, "Birds.xlsx");
    let mut bytes = Vec::new();
    assert!(h.save_as("/other/Wren.xlsx", calc_host::SpreadsheetFormat::Xlsx, |data| { bytes = data.to_vec(); Ok(()) }).unwrap());
    settle(&window);
    assert_eq!((read(), h.file().unwrap().location.as_deref()), ([0., 1.], Some("/other/Wren.xlsx")));
    let book = HostSession::open(Arc::new(MemorySource::new(bytes)), &Default::default(), Default::default()).unwrap();
    let sheet = book.host().loaded().sheet(book.host().sheets()[0].id()).unwrap();
    assert_eq!([1, 2].map(|c| sheet.formula(1, c).unwrap().cache().unwrap().value().to_value().as_number()), [Some(0.), Some(1.)]);
}

/// What Excel 16.0.20729.20116 calls copies of tables (sets 33 and 34): each name as given, its display name, the first copy.
#[test]
fn copies_of_tables_are_called_as_in_excel() {
    for (given, shown, copy) in [
        ("K", "K", "K_3"), ("K_", "K_", "K__3"), ("Birds", "Birds", "Birds3"), ("AB", "AB", "AB_3"), ("XFD", "XFD", "XFD_3"),
        ("XFE", "XFE", "XFE_3"), ("ABCD", "ABCD", "ABCD3"), ("r1c", "_r1c", "_r1c3"), ("rc", "rc_", "rc__3"), ("AB1", "AB1_", "AB1_3"),
        ("K1", "K1_", "K1__3"), ("K__", "K__", "K___3"), ("Sales_", "Sales_", "Sales_3"), ("ABCD_", "ABCD_", "ABCD_3"),
        ("Birds1", "Birds1", "Birds13"), ("Birds_1", "Birds_1", "Birds_13"), ("_K", "_K", "_K_3"),
    ] {
        let (h, s) = blank();
        let p = h.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
        let mut edit = edits(&h, &p);
        let at = |r, c| Key(s.0, s.1, r, c);
        edit(vec![Change::Model(ModelChange::Enter { at: at(1, 1), text: "Count".into(), over: false })]).unwrap();
        edit(vec![Change::Model(ModelChange::CreateTable {
            selected: Area(at(1, 1), at(2, 1)), headers: true, style: None, name: Some(shown.into()),
        })]).unwrap();
        edit(vec![Change::Model(ModelChange::CopySheet { sheet: s, before: None })]).unwrap();
        edit(vec![Change::Model(ModelChange::CopySheet { sheet: s, before: None })]).unwrap();
        let names = h.read_session(|b| b.host().model().definitions().tables().iter().map(|t| [t.name.clone(), t.display_name.clone()]).collect::<Vec<_>>()).unwrap();
        let next = format!("{}4", copy.strip_suffix('3').unwrap());
        assert_eq!(names[1..], [[copy.to_owned(), copy.to_owned()], [next.clone(), next]], "{given}");
    }
}

/// Fill Down takes a link along and no note, and leaves the note that is there (Excel 16.0.20729.20116, set 35).
#[test]
fn a_fill_takes_links_and_no_notes() {
    let (h, s) = blank();
    let p = h.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    let at = |r| Key(s.0, s.1, r, 2);
    let note = |r, text: &str| Change::Model(ModelChange::ReviewCell { at: at(r), change: calc_skin::ReviewChange::NewNote { text: text.into(), author: "Ann".into(), shown: false } });
    let mut edit = edits(&h, &p);
    edit(vec![Change::Model(ModelChange::Enter { at: at(2), text: "11".into(), over: false })]).unwrap();
    edit(vec![note(2, "Lake")]).unwrap();
    edit(vec![note(4, "Grove")]).unwrap();
    h.with_session(SelectionCause::Open, |book| {
        let sheet = book.host().sheets()[0].id();
        let key = |r| CellKey::new(sheet, r, 2).unwrap();
        let plan = calc_host::prepare_fill(book.host(), calc_host::value::GridArea::new(key(2), key(4)).unwrap(), true, false).unwrap().unwrap();
        assert!(book.dispatch(calc_host::SkinIntent::Command(calc_host::WorkbookCommand::Paste(plan))).accepted());
        let definitions = book.host().model().definitions();
        assert_eq!(definitions.review_notes(sheet).iter().map(|note| note.at.row()).collect::<Vec<_>>(), [2, 4]);
        assert!(book.host().model().cell(key(4)).is_some());
    });
}

/// The review's skip-line.md.
#[test]
fn skipped_cells_keep_their_sparklines() {
    let connect = |h: &SkinHost| h.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    let mut results = Vec::new();
    for wide in [false, true] {
        let (h, s) = blank();
        let p = connect(&h);
        let mut edit = edits(&h, &p);
        let at = |r, c| Key(s.0, s.1, r, c);
        let put = |r, c, text: &str| Change::Model(ModelChange::Enter { at: at(r, c), text: text.into(), over: false });
        let mut data = vec![put(2, 4, "47"), put(5, 4, "17"), put(5, 5, "31"), put(5, 7, "=SUM(D5:E5)")];
        for r in [2, 5, 6] {
            data.extend([put(r, 1, "29"), put(r, 2, "29"), put(r, 3, "47")]);
        }
        edit(data).unwrap();
        for (row, series) in [(2, 2), (5, 6)] {
            edit(vec![Change::Model(ModelChange::InsertSparklines {
                data: Area(at(series, 1), at(series, 3)), cells: Area(at(row, 4), at(row, 4)), kind: SparklineKind::Line,
            })]).unwrap();
        }
        let read = |host: &SkinHost| host.read_session(|b| {
            let sheet = b.host().sheets()[0].id();
            assert_eq!(calculated(b, CellKey::new(sheet, 5, 7).unwrap()), 78.);
            b.host().sparklines(sheet).into_iter().flat_map(|(_, lines)| lines)
                .find(|line| line.cell == CellKey::new(sheet, 5, 4).unwrap()).unwrap().values
        }).unwrap();
        let workbook = p.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp.workbook;
        let from = Area(at(2, 4), at(2, if wide { 5 } else { 4 }));
        p.run(Operation::CopyCells { workbook, copy: 1, from }).unwrap();
        edit(vec![Change::Model(ModelChange::PasteCopied {
            copy: 1, to: Area(at(5, 4), at(5, 4)),
            contents: PasteContents::Special { part: PastePart::All, transpose: false, skip_blanks: true, arithmetic: None },
        })]).unwrap();
        assert_eq!(read(&h), [29., 29., 47.].map(Some));
        let back = reopen_survey(&h);
        let port = connect(&back);
        edits(&back, &port)(vec![put(5, 3, "11")]).unwrap();
        let line = read(&back);
        println!("Include blank E2: {wide}. After changing C5, D5 shows {line:?}");
        assert_eq!(read(&reopen_survey(&back)), line);
        results.push(line);
    }
    assert_eq!(results, vec![vec![Some(29.), Some(29.), Some(11.)]; 2]);
}

/// The review's split-guard.md.
#[test]
fn fields_ask_before_they_take_data() {
    let mut results = Vec::new();
    for spill in [false, true] {
        for count in [29, 76] {
            let (h, s) = blank();
            let p = h.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
            let mut edit = edits(&h, &p);
            let at = |r, c| Key(s.0, s.1, r, c);
            let put = |r, c, text: &str| Change::Model(ModelChange::Enter {
                at: at(r, c), text: text.into(), over: false,
            });
            let mut data = vec![put(1, 1, &format!("Lake;{count}")), put(1, 5, "=SUM(C2:C3)"), put(2, 5, "=COUNT(C2:C3)")];
            if spill {
                data.push(put(1, 3, "=SEQUENCE(3,1,11,18)"));
            } else {
                data.extend([put(1, 3, "=11"), put(2, 3, "=29"), put(3, 3, "=47")]);
            }
            edit(data).unwrap();
            let read = |book: &SkinHost| book.read_session(|b| {
                let key = |r, c| CellKey::new(b.host().sheets()[0].id(), r, c).unwrap();
                (calculated(b, key(1, 5)), calculated(b, key(2, 5)), b.host().blocked_spill_area(key(1, 3)).is_some())
            }).unwrap();
            let original = (76., 2., false);
            assert_eq!(read(&h), original);
            let result = edit(vec![Change::Model(ModelChange::SplitText {
                column: Area(at(1, 1), at(1, 1)), to: at(2, 2), replace: false,
                split: TextSplit::Delimited { delimiters: ";".into(), join: false, qualifier: Some('"') },
                reads: vec![],
            })]);
            // A spill isn't asked about: a part of it doesn't change (Excel 16.0.20729, set 37).
            let says = if spill { "You can't change part of an array." } else { SPLIT_REPLACES };
            let stopped = matches!(&result, Err(Refusal::Excel { reason }) if reason == says);
            let after = read(&h);
            println!("spill={spill} Lake;{count}: {result:?}, sum, count and blocked {after:?}");
            if result.is_ok() {
                p.run(Operation::Undo).unwrap(); while h.advance() {}
                assert_eq!(read(&h), original);
                p.run(Operation::Redo).unwrap(); while h.advance() {}
                assert_eq!(read(&h), after);
            }
            assert_eq!(read(&reopen_survey(&h)), after);
            results.push((stopped, after));
        }
    }
    assert_eq!(results, vec![(true, (76., 2., false)); 4]);
}

/// The review's released-rows.md.
#[test]
fn an_entry_below_a_shortened_spill_is_saved() {
    use calc_host::{CalcMode, SkinIntent, SpreadsheetFormat};
    let classic = |h: &SkinHost| h.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    let put = |s: Sheet, r, c, text: &str| Change::Model(ModelChange::Enter {
        at: Key(s.0, s.1, r, c), text: text.into(), over: false,
    });
    let (start, s) = blank();
    let mut entries = vec![put(s, 1, 1, "4"), put(s, 2, 1, "11"),
        put(s, 1, 2, "=SEQUENCE(A1,1,A2,18)"), put(s, 1, 3, "=SUM(B1:B4)")];
    entries.extend((1..=63).map(|r| put(s, r, 4, &format!("=A2+{r}"))));
    edits(&start, &classic(&start))(entries).unwrap();
    let mut base = Vec::new();
    start.with_session(SelectionCause::Open, |b| b.save_copy(&Default::default(), &mut base).unwrap());
    let sum = |b: &HostSession| calculated(b, CellKey::new(b.host().sheets()[0].id(), 1, 3).unwrap());
    let reopen = |bytes: Vec<u8>| {
        let mut b = HostSession::open(Arc::new(MemorySource::new(bytes)), &Default::default(), Default::default())
            .map_err(|e| format!("{e:?}"))?;
        assert!(b.dispatch(SkinIntent::Rebuild).accepted());
        while b.has_pending_calculation() { b.advance_calculation(); }
        Ok::<_, String>(sum(&b))
    };
    let early = ["97", "=97"].map(|entry| {
        let window = WireSession::open_blank(Default::default()).unwrap();
        let h = window.host();
        h.follow_active_workbook();
        let p = classic(h);
        p.welcome().unwrap();
        let open = WorkbookRequest::Open { name: "Birds.xlsx".into() };
        let reply = p.handle(Packet { envelope: Envelope::new(1, Message::WorkbookRequest(open)), bytes: Some(base.clone()) });
        assert!(matches!(reply.envelope.message, Message::WorkbookReply(WorkbookReply::Stamp(_))));
        h.set_file_location("Birds.xlsx".into());
        settle(&window);
        let s = h.read_session(|b| {
            assert_eq!(b.calc_mode(), CalcMode::Automatic);
            assert_eq!(sum(b), 152.);
            Sheet::of(b.host().sheets()[0].id())
        }).unwrap();
        let save = || {
            let mut bytes = Vec::new();
            assert!(h.save_as("Birds.xlsx", SpreadsheetFormat::Xlsx, |data| { bytes = data.to_vec(); Ok(()) }).unwrap());
            bytes
        };
        let mut edit = edits(h, &p);
        edit(vec![put(s, 1, 1, "2")]).unwrap();
        assert_eq!(h.read_session(sum).unwrap(), 40.);
        edit(vec![put(s, 3, 2, entry)]).unwrap();
        assert_eq!(reopen(save()), Ok(137.));
        let stamp = p.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
        p.commit(Batch {
            id: "3".into(), workbook: Some(stamp.workbook), base: Some(stamp.model),
            expects: vec![], selection_seq: None, label: None, changes: vec![put(s, 2, 1, "13")],
        }).unwrap();
        // Save between calculation turns. Do not finish the calculation until we have the bytes.
        assert!(h.has_pending_calculation());
        let first = save();
        settle(&window);
        assert_eq!(h.read_session(sum).unwrap(), 141.);
        assert!(!h.file().unwrap().unsaved);
        assert_eq!(reopen(save()), Ok(141.));
        let result = reopen(first);
        println!("B3 {entry}: first save 137, second save {result:?}, after completion 141");
        result
    });
    assert_eq!(early, [Ok(141.), Ok(141.)]);
}
