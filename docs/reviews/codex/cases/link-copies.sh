#!/usr/bin/env bash
# Run from the checkout being tested. Use Classic's own clipboard bridge and page helpers.
source "$(dirname "$0")/shell-case.sh"
sed "s@^mod page;@#[path = \"$tests/page/mod.rs\"] mod page;@" "$tests/system_clipboard.rs" >"$out/link_copies.rs"
cat >>"$out/link_copies.rs" <<'RS'

#[test]
fn review_link_copies() {
    use calc_skin::{Change, HyperlinkTarget, Interest, ModelChange, SelectionCause,
        WorkbookPort, query::{Cells, Query}};
    let linked = || {
        let p = Page::open();
        enter(&p, 1, 1, "11");
        enter(&p, 1, 4, "Lake notes");
        let link = ModelChange::SetCellHyperlink {
            at: p.at(1, 1), target: HyperlinkTarget::Internal("D1".into()), display: None, tooltip: None,
        };
        dna_kit::changes::submit(p.session, "Lake", vec![Change::Model(link)], || {}).unwrap();
        p.settle();
        p
    };
    let reopen = |p: &Page| {
        let mut bytes = Vec::new();
        p.host.with_session(SelectionCause::Open, |b| b.save_copy(&Default::default(), &mut bytes).unwrap());
        p.session.open("Birds.xlsx".into(), bytes);
        p.settle();
    };
    let both = [1, 2].map(|_| Some(HyperlinkTarget::Internal("Sheet1!D1".into())));
    let mut seen = Vec::new();
    for split in [true, false] {
        let p = linked();
        let held = clipboard(&p);
        enter(&p, 1, 3, "=SUM(B1:B2)");
        let copy = |first, last| {
            select(&p, (1, 1), (1, 1));
            assert!(p.press("Ctrl+C", Focus::Stage));
            p.settle();
            let text = held.borrow().clone().unwrap();
            assert_eq!(text, "11\r\n");
            select(&p, (first, 2), (last, 2));
            let revision = p.session.stamp().unwrap().model.0;
            paste(&p, &text);
            assert_eq!(p.session.stamp().unwrap().model.0, revision + 1, "{:?}", p.session.last_refusal());
        };
        let read = || {
            let q = Cells { interest: Interest::Area(Area(p.at(1, 2), p.at(2, 3))) };
            let cells = Cells::decode(p.port.ask(q.request(), page::BUDGET).unwrap()).unwrap().body.cells;
            let cell = |r, c| cells.iter().find(|x| x.at == p.at(r, c)).unwrap();
            assert_eq!(cell(1, 3).shown.value.display(), "22");
            [1, 2].map(|r| {
                let c = cell(r, 2);
                assert_eq!(c.shown.value.display(), "11");
                c.hyperlink.as_ref().map(|h| h.target.clone())
            })
        };
        if split { copy(1, 1); copy(2, 2); } else { copy(1, 2); }
        assert_eq!(read(), both);
        reopen(&p);
        assert_eq!(read(), both);
        copy(1, 1);
        let links = read();
        assert!(p.press("Ctrl+z", Focus::Stage));
        p.settle();
        assert_eq!(read(), both);
        assert!(p.press("Ctrl+y", Focus::Stage));
        p.settle();
        assert_eq!(read(), links);
        reopen(&p);
        assert_eq!(read(), links);
        println!("Separate first copies: {split}. After repeating just B1, links: {links:?}");
        seen.push(links);
    }
    // The second fill writes C1 only. B1 is its source.
    for split in [true, false] {
        let p = linked();
        let fill = |left, right| {
            select(&p, (1, left), (1, right));
            assert!(p.press("Ctrl+r", Focus::Stage));
            p.settle();
            assert!(p.session.last_refusal().is_none());
        };
        let read = || {
            let q = Cells { interest: Interest::Area(Area(p.at(1, 1), p.at(1, 3))) };
            let cells = Cells::decode(p.port.ask(q.request(), page::BUDGET).unwrap()).unwrap().body.cells;
            let links = [1, 2, 3].map(|col| {
                let c = cells.iter().find(|x| x.at == p.at(1, col)).unwrap();
                assert_eq!(c.shown.value.display(), "11");
                c.hyperlink.as_ref().map(|h| h.target.clone())
            });
            let [a, b, c] = links;
            assert_eq!(a, Some(HyperlinkTarget::Internal("Sheet1!D1".into())));
            [b, c]
        };
        if split { fill(1, 2); fill(2, 3); } else { fill(1, 3); }
        assert_eq!(read(), both);
        fill(2, 3);
        let links = read();
        reopen(&p);
        assert_eq!(read(), links);
        println!("Separate first fills: {split}. After filling C1 from B1, links: {links:?}");
        seen.push(links);
    }
    // Excel set 37: a partial overwrite removes the whole shared link.
    // Separate copies are independent. Filling from the shared link also loses the source.
    assert_eq!(seen, [both.clone(), [both[0].clone(), None], both, [None, None]]);
}
RS
run_case link_copies review_link_copies
