#!/usr/bin/env bash
# Run from the checkout being tested. Use Classic's own clipboard bridge and page helpers.
source "$(dirname "$0")/shell-case.sh"
sed "s@^mod page;@#[path = \"$tests/page/mod.rs\"] mod page;@" "$tests/system_clipboard.rs" >"$out/link_copies.rs"
cat >>"$out/link_copies.rs" <<'RS'

#[test]
fn review_link_copies() {
    use calc_skin::{Change, HyperlinkTarget, Interest, ModelChange, SelectionCause,
        WorkbookPort, query::{Cells, Query}};
    let mut seen = Vec::new();
    for split in [true, false] {
        let p = Page::open();
        let held = clipboard(&p);
        enter(&p, 1, 1, "11");
        enter(&p, 1, 4, "Lake notes");
        enter(&p, 1, 3, "=SUM(B1:B2)");
        let link = ModelChange::SetCellHyperlink {
            at: p.at(1, 1), target: HyperlinkTarget::Internal("D1".into()), display: None, tooltip: None,
        };
        dna_kit::changes::submit(p.session, "Lake", vec![Change::Model(link)], || {}).unwrap();
        p.settle();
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
        let reopen = || {
            let mut bytes = Vec::new();
            p.host.with_session(SelectionCause::Open, |b| b.save_copy(&Default::default(), &mut bytes).unwrap());
            p.session.open("Birds.xlsx".into(), bytes);
            p.settle();
        };
        let both = [1, 2].map(|_| Some(HyperlinkTarget::Internal("Sheet1!D1".into())));
        if split { copy(1, 1); copy(2, 2); } else { copy(1, 2); }
        assert_eq!(read(), both);
        reopen();
        assert_eq!(read(), both);
        copy(1, 1);
        let links = read();
        assert!(p.press("Ctrl+z", Focus::Stage));
        p.settle();
        assert_eq!(read(), both);
        assert!(p.press("Ctrl+y", Focus::Stage));
        p.settle();
        assert_eq!(read(), links);
        reopen();
        assert_eq!(read(), links);
        println!("Separate first copies: {split}. After repeating just B1, links: {links:?}");
        seen.push((links, both));
    }
    for (actual, expected) in seen { assert_eq!(actual, expected); }
}
RS
run_case link_copies review_link_copies
