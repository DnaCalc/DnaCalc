#!/usr/bin/env bash
# Drive Classic windows on the same application and reopen saved copies.
source "$(dirname "$0")/shell-case.sh"
sed "s@^mod page;@#[path = \"$tests/page/mod.rs\"] mod page;@" "$tests/system_clipboard.rs" >"$out/window.rs"
cat >>"$out/window.rs" <<'RS'

fn price_windows() -> (Page, Page) {
    let source = Page::open();
    source.host.keep_to_own_window(&Default::default());
    let other = source.host.make_empty_beside().unwrap();
    let dest = Page::on(source.host.beside(other).unwrap(), dna_view_classic::install, Default::default());
    clipboard(&dest);
    system_clipboard::number_copies_from(source.session, 101);
    system_clipboard::number_copies_from(dest.session, 202);
    enter(&dest, 2, 2, "=8*5");
    enter(&dest, 4, 2, "=SUM(B1:B3)");
    enter(&source, 1, 1, "17");
    enter(&source, 2, 1, "29");
    (source, dest)
}

fn open_copy(page: &Page, saved: &Page, name: &str) {
    let mut bytes = Vec::new();
    page.host.with_session(calc_skin::SelectionCause::Open, |book| {
        book.save_copy(&calc_host::SavePolicy::default(), &mut bytes).unwrap();
    });

    saved.session.open(name.into(), bytes);
    saved.settle();
    assert_eq!(saved.host.file().unwrap().name, name);
    assert_eq!(saved.session.stamp().unwrap().model.0, 0);
}

fn saved_prices(source: &Page, dest: &Page) -> ([String; 5], Option<String>) {
    source.settle();
    let cells = |a: &Page, b: &Page| [
        a.shown(a.at(1, 1)), a.shown(a.at(2, 1)),
        b.shown(b.at(1, 2)), b.shown(b.at(2, 2)), b.shown(b.at(4, 2)),
    ];
    let live = cells(source, dest);
    let (a, b) = (reopen(source), reopen(dest));
    let saved = cells(&a, &b);
    let formula = b.host.read_session(|book| book.host().shown_formula(b.at(2, 2).cell().unwrap())).unwrap();
    println!("A1 A2 / B1 B2 B4: live {live:?}, reopened {saved:?}, B2 {formula:?}");
    assert_eq!(saved, live);
    (saved, formula)
}

fn replace_cut(cut: bool, menu: bool, input: Input) -> ([String; 5], Option<String>) {
    let (source, dest) = price_windows();
    if cut {
        let held = clipboard(&source);
        select(&source, (1, 1), (2, 1));
        assert!(source.press("Ctrl+X", Focus::Stage));
        assert_eq!(held.take().unwrap(), "17\r\n29\r\n");
        dest.settle();
        assert!(dest.session.copy_mark().is_some_and(|mark| mark.elsewhere && mark.cut));
    }
    select(&dest, (1, 2), (1, 2));
    assert_eq!(dest.shown(dest.at(4, 2)), "40");
    if menu {
        // Like hold_menu_paste, but let us check both workbooks even if no read was requested.
        let pending = Rc::new(RefCell::new(None));
        let reply = pending.clone();
        system_clipboard::attach(dest.session, Bridge {
            write: Rc::new(|_, done| done(true)),
            read: Some(Rc::new(move |done| *reply.borrow_mut() = Some(done))),
        });
        dest.session.command(dna_kit::paste_special::PASTE).unwrap();
        let read = pending.take();
        println!("cut={cut}, menu requested the clipboard: {}", read.is_some());
        if let Some(done) = read {
            done(Some(input));
        }
    } else {
        assert!(!dest.press("Ctrl+V", Focus::Stage));
        assert!(system_clipboard::paste_event(dest.session, input));
    }
    dest.settle();
    saved_prices(&source, &dest)
}

#[test]
fn old_cut() {
    let expected = (["17", "29", "7", "40", "47"].map(String::from), Some("=8*5".to_owned()));
    assert_eq!(replace_cut(true, false, table(vec![vec!["7".into()]])), expected);
    assert_eq!(replace_cut(true, false, Input::Text("7".into())), expected);
}

#[test]
fn menu_price() {
    let price = || table(vec![vec!["7".into()]]);
    let expected = (["17", "29", "7", "40", "47"].map(String::from), Some("=8*5".to_owned()));
    assert_eq!(replace_cut(false, true, price()), expected);
    assert_eq!(replace_cut(true, false, price()), expected);
    assert_eq!(replace_cut(true, true, price()), expected);
}

fn cut_price(source: &Page) -> system_clipboard::Output {
    let held = Rc::new(RefCell::new(None));
    let write = held.clone();
    system_clipboard::attach(source.session, Bridge {
        write: Rc::new(move |output, done| {
            write.replace(Some(output));
            done(true);
        }),
        read: None,
    });
    select(source, (1, 1), (1, 1));
    assert!(source.press("Ctrl+X", Focus::Stage));
    let cut = held.take().unwrap();
    assert_eq!(cut.text, "17\r\n");
    assert_eq!(cut.rows, [["17"]]);
    cut
}

fn paste_price(dest: &Page, row: u32, cut: &system_clipboard::Output, as_table: bool) {
    select(dest, (row, 2), (row, 2));
    if as_table {
        assert!(!dest.press("Ctrl+V", Focus::Stage));
        assert!(system_clipboard::paste_event(dest.session, Input::Table {
            rows: cut.rows.clone(), styles: Default::default(), copy: Some(cut.id),
        }));
        dest.settle();
    } else {
        paste(dest, &cut.text);
    }
}

#[test]
fn spent_cut() {
    let check = |as_table| {
        let (source, dest) = price_windows();
        let cut = cut_price(&source);
        dest.settle();
        assert!(dest.session.copy_mark().is_some_and(|mark| mark.elsewhere && mark.cut));
        paste_price(&dest, 1, &cut, as_table);
        assert!(dest.session.copy_mark().is_none());
        assert_eq!(source.shown(source.at(1, 1)), "");
        assert_eq!(dest.shown(dest.at(1, 2)), "17");
        assert_eq!(dest.shown(dest.at(4, 2)), "57");
        paste_price(&dest, 2, &cut, as_table); // Same clipboard, no intervening Copy.
        println!("table={as_table}, second Paste: {:?}", dest.session.last_refusal());
        saved_prices(&source, &dest)
    };
    let expected = (["", "29", "17", "40", "57"].map(String::from), Some("=8*5".to_owned()));
    assert_eq!(check(true), expected);
    assert_eq!(check(false), expected);
}

#[test]
fn third_window() {
    for saw_cut in [true, false] {
        let (source, dest) = price_windows();
        let other = source.host.make_empty_beside().unwrap();
        let third = Page::on(source.host.beside(other).unwrap(), dna_view_classic::install, Default::default());
        clipboard(&third);
        system_clipboard::number_copies_from(third.session, 303);
        enter(&third, 1, 2, "11");
        enter(&third, 2, 2, "=8*5");
        enter(&third, 4, 2, "=SUM(B1:B3)");
        let activate = |page: &Page| {
            page.host.runtime().activate_workbook(page.host.shown_workbook().unwrap());
            page.settle();
        };
        activate(&source);
        let cut = cut_price(&source);
        if saw_cut {
            third.settle(); // The only difference: process updates before the first Paste too.
            assert!(third.session.copy_mark().is_some_and(|mark| mark.elsewhere && mark.cut));
        }
        activate(&dest);
        paste_price(&dest, 1, &cut, true);
        activate(&third);
        assert!(third.session.copy_mark().is_none());
        assert_eq!(third.shown(third.at(4, 2)), "51");
        paste_price(&third, 2, &cut, true);
        println!("saw_cut={saw_cut}, second Paste: {:?}", third.session.last_refusal());
        assert_eq!(saved_prices(&source, &dest).0, ["", "29", "17", "40", "57"]);
        let expected = (["", "29", "11", "40", "51"].map(String::from), Some("=8*5".to_owned()));
        let saved = saved_prices(&source, &third);
        if saved != expected {
            assert!(third.press("Ctrl+z", Focus::Stage));
            assert_eq!(saved_prices(&source, &third), expected);
            assert!(third.press("Ctrl+y", Focus::Stage));
            assert_eq!(saved_prices(&source, &third), saved);
        }
        assert_eq!(saved, expected);
    }
}

#[test]
fn quick_copy() {
    for (older_dest, table) in [(false, true), (true, false), (true, true)] {
        let (first, second) = price_windows();
        // Give the windows identical content so either can make the first Copy.
        enter(&second, 1, 1, "17");
        enter(&second, 2, 1, "29");
        enter(&first, 2, 2, "=8*5");
        enter(&first, 4, 2, "=SUM(B1:B3)");
        let (source, dest) = if older_dest { (&second, &first) } else { (&first, &second) };
        enter(dest, 1, 4, "7");
        let pending = Rc::new(RefCell::new(None));
        for page in [source, dest] {
            let write = pending.clone();
            system_clipboard::attach(page.session, Bridge {
                write: Rc::new(move |out, done| *write.borrow_mut() = Some((out, done))),
                read: None,
            });
        }
        source.host.runtime().activate_workbook(source.host.shown_workbook().unwrap());
        select(source, (1, 1), (2, 1));
        assert!(source.press("Ctrl+C", Focus::Stage));
        let (old, written) = pending.take().unwrap();
        written(true);
        assert_eq!(old.rows, [["17"], ["29"]]);

        dest.host.runtime().activate_workbook(dest.host.shown_workbook().unwrap());
        select(dest, (1, 4), (1, 4));
        assert!(dest.press("Ctrl+C", Focus::Stage));
        let (new, written) = pending.take().unwrap();
        assert_eq!(new.rows, [["7"]]);
        assert_eq!(old.id > new.id, older_dest);
        println!("table={table}, first Copy {}, second Copy {}", old.id, new.id);
        // As in rapid_paste_uses_the_latest_copy, the second write is still waiting.
        paste_price(dest, 1, &old, table);
        written(true);
        let saved = saved_prices(source, dest);
        assert!(dest.press("Ctrl+z", Focus::Stage));
        let formula = Some("=8*5".to_owned());
        assert_eq!(saved_prices(source, dest), (["17", "29", "", "40", "40"].map(String::from), formula.clone()));
        assert!(dest.press("Ctrl+y", Focus::Stage));
        assert_eq!(saved_prices(source, dest), saved);
        assert_eq!(saved, (["17", "29", "7", "40", "47"].map(String::from), formula));
    }
}

#[test]
fn sheet_prices() {
    use calc_skin::grid::{Key, Sheet};
    let tabs = |page: &Page| {
        let sheets = page.session.summary().unwrap().sheets;
        assert_eq!(sheets.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["Sheet2", "Sheet1"]);
        [sheets[0].sheet, sheets[1].sheet]
    };
    let at = |sheet: Sheet, col| Key(sheet.0, sheet.1, 1, col);
    let read = |page: &Page| tabs(page).map(|sheet| [1, 2].map(|col| page.shown(at(sheet, col))));
    let group = |page: &Page| {
        let both = tabs(page);
        page.host.runtime().activate_workbook(page.host.shown_workbook().unwrap());
        page.session.select_cell(at(both[0], 1));
        page.settle();
        page.session.group_worksheets(both.to_vec());
        page.settle();
        assert_eq!(page.session.selection().unwrap().grouped, both);
        assert_eq!(page.session.active(), Some(at(both[0], 1)));
    };
    for from_file in [false, true] {
        let book = Page::open();
        enter(&book, 1, 1, "29");
        assert!(book.press("Shift+F11", Focus::Stage));
        clipboard(&book);
        book.session.select_cell(at(tabs(&book)[0], 1));
        book.settle();
        paste(&book, "17");
        let file = reopen(&book);
        assert_eq!(read(&book), read(&file));
        let source = if from_file { &file } else { &book };
        assert_eq!(read(source), [["17", ""], ["29", ""]]);
        source.host.keep_to_own_window(&Default::default());
        let other = source.host.make_empty_beside().unwrap();
        let dest = Page::on(source.host.beside(other).unwrap(), dna_view_classic::install, Default::default());
        clipboard(&dest);
        enter(&dest, 1, 2, "=A1*3");
        assert!(dest.press("Shift+F11", Focus::Stage));
        dest.session.select_cell(at(tabs(&dest)[0], 2));
        dest.settle();
        paste(&dest, "=A1*2");
        let before = read(&dest);
        assert_eq!(before, [["", "0"], ["", "0"]]);
        let held = clipboard(source);
        group(source);
        assert!(source.press("Ctrl+C", Focus::Stage));
        let text = held.take().unwrap();
        assert_eq!(text, "17\r\n");
        group(&dest);
        assert!(dest.session.copy_mark().is_some_and(|mark| mark.elsewhere));
        paste(&dest, &text);
        let live = read(&dest);
        println!("reopened source={from_file}, {:?} to {:?}: {live:?}", tabs(source), tabs(&dest));
        assert_eq!(read(&reopen(&dest)), live);
        assert!(dest.press("Ctrl+z", Focus::Stage));
        assert_eq!(read(&dest), before);
        assert!(dest.press("Ctrl+y", Focus::Stage));
        assert_eq!(read(&reopen(&dest)), live);
        assert_eq!(read(source), [["17", ""], ["29", ""]]);
        assert_eq!(live, [["17", "34"], ["29", "87"]]);
    }
}

fn reopen(page: &Page) -> Page {
    let saved = Page::open();
    open_copy(page, &saved, "Prices.xlsx");
    saved
}

#[test]
fn sheet_links() {
    use calc_skin::grid::{Key, Sheet};
    let tabs = |p: &Page| {
        let sheets = p.session.summary().unwrap().sheets;
        assert_eq!(sheets.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["Sheet3", "Sheet2", "Sheet1"]);
        [sheets[0].sheet, sheets[1].sheet, sheets[2].sheet]
    };
    let at = |s: Sheet, col| Key(s.0, s.1, 1, col);
    let activate = |p: &Page| {
        p.host.runtime().activate_workbook(p.host.shown_workbook().unwrap());
        p.settle();
        assert_eq!(p.host.runtime().active_workbook(), p.host.shown_workbook());
    };
    let orders = |source: &Page| {
        source.host.keep_to_own_window(&Default::default());
        let other = source.host.make_empty_beside().unwrap();
        let p = Page::on(source.host.beside(other).unwrap(), dna_view_classic::install, Default::default());
        activate(&p);
        clipboard(&p);
        p
    };
    let put = |p: &Page, cell, text: &str| {
        p.session.select_cell(cell);
        p.settle();
        p.session.begin_edit(cell, Some(text.into()));
        p.session.commit_edit();
        p.settle();
        assert_eq!(p.session.last_refusal(), None);
    };
    let group = |p: &Page| {
        activate(p);
        let [first, _, last] = tabs(p);
        p.session.select_cell(at(first, 1));
        p.settle();
        p.session.group_worksheets(vec![first, last]);
        p.settle();
        assert_eq!(p.session.selection().unwrap().grouped, [first, last]);
        assert_eq!(p.session.active(), Some(at(first, 1)));
    };
    let totals = |p: &Page| tabs(p).map(|s| p.shown(at(s, 2)));
    let formulas = |p: &Page| {
        let sheets = tabs(p);
        p.host.read_session(|book| sheets.map(|s| book.host().shown_formula(at(s, 1).cell().unwrap()).unwrap())).unwrap()
    };
    for both_reopened in [true, false] {
        let original = Page::open();
        for _ in 0..2 { assert!(original.press("Shift+F11", Focus::Stage)); }
        for s in tabs(&original) { put(&original, at(s, 1), "17"); }
        let source = reopen(&original);
        let dest = orders(&source);
        let prepare = |p: &Page| {
            for _ in 0..2 { assert!(p.press("Shift+F11", Focus::Stage)); }
            for (i, s) in tabs(p).into_iter().enumerate() { put(p, at(s, 2), &format!("=A1*{}", i + 2)); }
            put(p, at(tabs(p)[1], 1), "=5+6");
        };
        if both_reopened {
            let blank = Page::open();
            prepare(&blank);
            open_copy(&blank, &dest, "Orders.xlsx");
        } else {
            prepare(&dest);
        }
        assert_eq!(totals(&dest), ["0", "33", "0"]);
        let held = clipboard(&source);
        group(&source);
        assert!(source.press("Ctrl+C", Focus::Stage));
        assert_eq!(held.take().unwrap(), "17\r\n");
        group(&dest);
        assert!(dest.session.copy_mark().is_some_and(|m| m.elsewhere));
        dest.session.command("classic.paste-link").unwrap();
        dest.settle();
        assert_eq!(totals(&dest), ["34", "33", "68"]);
        let links = formulas(&dest);
        activate(&source);
        source.session.group_worksheets(vec![]);
        source.settle();
        put(&source, at(tabs(&source)[0], 1), "73");
        assert_eq!(tabs(&source).map(|s| source.shown(at(s, 1))), ["73", "17", "17"]);
        let live = totals(&dest);
        let prices = reopen(&source);
        let back = orders(&prices);
        open_copy(&dest, &back, "Orders.xlsx");
        prices.settle();
        back.settle();
        assert_eq!(formulas(&back), links);
        assert_eq!(totals(&back), live);
        println!("both reopened before Paste Link={both_reopened}: {links:?}, live and saved: {live:?}");
        assert_eq!(live, ["146", "33", "68"]);
        assert_eq!(links, ["=[Prices.xlsx]Sheet3!$A$1", "=5+6", "=[Prices.xlsx]Sheet1!$A$1"]);
    }
}
RS
run_case window "${CASE:-old_cut}"
