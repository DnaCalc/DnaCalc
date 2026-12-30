#!/usr/bin/env bash
# Extend the native system clipboard test in the build directory only.
source "$(dirname "$0")/shell-case.sh"
sed "s@^mod page;@#[path = \"$tests/page/mod.rs\"] mod page;@" "$tests/system_clipboard.rs" >"$out/visible.rs"
cat >>"$out/visible.rs" <<'RS'

#[test]
fn visible_total() {
    let source = Page::open();
    let held = clipboard(&source);
    for (row, amount) in [(1, "2"), (2, "40"), (3, "7")] {
        enter(&source, row, 1, amount);
    }
    let copy = |visible| {
        select(&source, (1, 1), (3, 1));
        if visible {
            assert!(source.press("Alt+;", Focus::Stage));
        }
        assert!(source.press("Ctrl+C", Focus::Stage));
        held.borrow_mut().take().unwrap()
    };
    let all = copy(false);
    assert_eq!(all, "2\r\n40\r\n7\r\n");
    select(&source, (2, 1), (2, 1));
    assert!(source.press("Ctrl+9", Focus::Stage));
    let ordinary = copy(false);
    let visible = copy(true);
    assert_eq!(selected(&source), [1, 3].map(|r| Area(source.at(r, 1), source.at(r, 1))));
    assert_eq!(visible, "2\r\n7\r\n");

    // A separate instance has no workbook snapshot, just the text from Copy.
    let receiver = Page::open();
    let _held = clipboard(&receiver);
    let total = |column, formula: &str, text: &str| {
        select(&receiver, (1, column), (1, column));
        paste(&receiver, text);
        enter(&receiver, 4, column, formula);
        receiver.shown(receiver.at(4, column))
    };
    assert_eq!(total(1, "=SUM(A1:A3)", &all), "49");
    assert_eq!(total(2, "=SUM(B1:B3)", &visible), "9");
    let amount = total(3, "=SUM(C1:C3)", &ordinary);
    println!("After Hide, ordinary Copy sent {ordinary:?} and the receiving total was {amount}");
    assert_eq!((ordinary, amount), (visible, "9".into()));
}
RS
run_case visible visible_total
