#!/usr/bin/env bash
# Drive two Classic windows on the same application, then reopen each file separately.
source "$(dirname "$0")/shell-case.sh"
sed "s@^mod page;@#[path = \"$tests/page/mod.rs\"] mod page;@" "$tests/system_clipboard.rs" >"$out/window.rs"
cat >>"$out/window.rs" <<'RS'

#[test]
fn old_cut() {
    let check = |as_table| {
        let source = Page::open();
        source.host.keep_to_own_window(&Default::default());
        let held = clipboard(&source);
        let other = source.host.make_empty_beside().unwrap();
        let dest = Page::on(source.host.beside(other).unwrap(), dna_view_classic::install, Default::default());
        clipboard(&dest);
        system_clipboard::number_copies_from(source.session, 101);
        system_clipboard::number_copies_from(dest.session, 202);
        enter(&dest, 2, 2, "=8*5");
        enter(&dest, 4, 2, "=SUM(B1:B3)");
        enter(&source, 1, 1, "17");
        enter(&source, 2, 1, "29");
        select(&source, (1, 1), (2, 1));
        assert!(source.press("Ctrl+X", Focus::Stage));
        assert_eq!(held.take().unwrap(), "17\r\n29\r\n");
        dest.settle();
        select(&dest, (1, 2), (1, 2));
        assert!(dest.session.copy_mark().is_some_and(|mark| mark.elsewhere && mark.cut));
        assert_eq!(dest.shown(dest.at(4, 2)), "40");

        // Another program has copied 7, replacing both old prices.
        if as_table {
            assert!(!dest.press("Ctrl+V", Focus::Stage));
            assert!(system_clipboard::paste_event(dest.session, table(vec![vec!["7".into()]])));
            dest.settle();
        } else {
            paste(&dest, "7");
        }
        source.settle();
        let cells = |a: &Page, b: &Page| [
            a.shown(a.at(1, 1)), a.shown(a.at(2, 1)),
            b.shown(b.at(1, 2)), b.shown(b.at(2, 2)), b.shown(b.at(4, 2)),
        ];
        let reopen = |page: &Page| {
            let mut bytes = Vec::new();
            page.host.with_session(calc_skin::SelectionCause::Open, |book| {
                book.save_copy(&calc_host::SavePolicy::default(), &mut bytes).unwrap();
            });
            let saved = Page::open();
            saved.session.open("Prices.xlsx".into(), bytes);
            saved.settle();
            assert_eq!(saved.session.stamp().unwrap().model.0, 0);
            saved
        };
        let live = cells(&source, &dest);
        let (a, b) = (reopen(&source), reopen(&dest));
        let saved = cells(&a, &b);
        let formula = b.host.read_session(|book| book.host().shown_formula(b.at(2, 2).cell().unwrap())).unwrap();
        println!("table={as_table}, A1 A2 / B1 B2 B4: live {live:?}, reopened {saved:?}, B2 {formula:?}");
        assert_eq!(saved, live);
        (saved, formula)
    };
    let expected = (["17", "29", "7", "40", "47"].map(String::from), Some("=8*5".to_owned()));
    assert_eq!(check(true), expected);
    assert_eq!(check(false), expected);
}
RS
run_case window old_cut
