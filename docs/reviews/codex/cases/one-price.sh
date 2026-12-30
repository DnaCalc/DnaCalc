#!/usr/bin/env bash
# Use Classic's paste event and workbook service without changing the checkout under test.
source "$(dirname "$0")/shell-case.sh"
sed "s@^mod page;@#[path = \"$tests/page/mod.rs\"] mod page;@" "$tests/system_clipboard.rs" >"$out/price.rs"
cat >>"$out/price.rs" <<'RS'

#[test]
fn one_price() {
    let check = |as_table| {
        let page = Page::open();
        let held = clipboard(&page);
        enter(&page, 1, 1, "7");
        enter(&page, 2, 2, "=8*5");
        enter(&page, 4, 2, "=SUM(B1:B3)");
        let read = || [1, 2, 4].map(|row| page.shown(page.at(row, 2)));
        assert_eq!(read(), ["", "40", "40"]);
        select(&page, (1, 1), (3, 1));
        assert!(page.press("Ctrl+C", Focus::Stage));
        assert_eq!(held.take().unwrap(), "7\r\n\r\n\r\n");

        // Another program has since copied a single price, with no other rows.
        select(&page, (1, 2), (1, 2));
        if as_table {
            assert!(!page.press("Ctrl+V", Focus::Stage));
            assert!(system_clipboard::paste_event(page.session, table(vec![vec!["7".into()]])));
            page.settle();
        } else {
            paste(&page, "7");
        }
        let pasted = read();
        assert!(page.press("Ctrl+z", Focus::Stage));
        assert_eq!(read(), ["", "40", "40"]);
        assert!(page.press("Ctrl+y", Focus::Stage));
        assert_eq!(read(), pasted);
        let bytes = page.host.with_session(calc_skin::SelectionCause::Open, |book| {
            let mut bytes = Vec::new();
            book.save_copy(&calc_host::SavePolicy::default(), &mut bytes).unwrap();
            bytes
        });
        page.session.open("Prices.xlsx".into(), bytes);
        page.settle();
        assert_eq!(page.session.stamp().unwrap().model.0, 0);
        let reopened = read();
        let formula = page.host.read_session(|book| book.host().shown_formula(page.at(2, 2).cell().unwrap())).unwrap();
        println!("table={as_table}, B1 B2 B4: pasted {pasted:?}, reopened {reopened:?}, B2 formula {formula:?}");
        assert_eq!(reopened, pasted);
        (reopened, formula)
    };
    let expected = (["7", "40", "47"].map(String::from), Some("=8*5".to_owned()));
    assert_eq!(check(true), expected);
    assert_eq!(check(false), expected);
}
RS
run_case price one_price
