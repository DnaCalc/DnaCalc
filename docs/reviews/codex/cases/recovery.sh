#!/usr/bin/env bash
# Run from the checkout under test with Bash, jq and the project toolchain.
set -eu
out=${1:-$(mktemp -d)}
mkdir -p "$out"
cargo test --locked --target-dir "$out" --config 'profile.dev.package."*".opt-level=0' \
    -p dna-shell --test recovery --no-run --message-format=json >"$out/recovery-build.json"
export CARGO_MANIFEST_DIR="$PWD/apps/dna-shell"
tests="$CARGO_MANIFEST_DIR/tests"
# Extend the native recovery harness in the build directory only.
sed "s@^mod page;@#[path = \"$tests/page/mod.rs\"] mod page;@" "$tests/recovery.rs" >"$out/retry.rs"
cat >>"$out/retry.rs" <<'RS'

#[test]
fn retry_after_partial_restore() {
    for blocked in [false, true] {
        let store = Rc::new(MemoryStore::default());
        let start = || {
            let page = Page::following();
            recovery::attach(page.session, store.clone());
            page.settle();
            page
        };
        let journal = |slot| store.text(slot).and_then(|text| Recovery::read(&text));
        let file = calc_host::blank_package();
        let lost = start();
        enter(&lost, 2, 1, "first");
        lost.session.open("Sales.xlsx".into(), file.clone());
        lost.settle();
        enter(&lost, 3, 1, "second");
        assert_eq!(journal(Slot::Current).unwrap().books.len(), 2);
        drop(lost);

        let page = start();
        assert_eq!(journal(Slot::Recovered).unwrap().books.len(), 2);
        let restore = || {
            page.session.command(recovery::RESTORE).unwrap();
            page.settle();
            println!("blocked={blocked}: {}", dna_shell::workbook::probe(page.session)["recovery"]["outcome"]);
        };
        if blocked {
            // Simulate one unavailable read of the file copy. Neither journal is changed by the test.
            let key = store.bases().pop().unwrap();
            store.drop_base(&key);
            restore();
            assert_eq!(page.shown(page.at(2, 1)), "first");
            assert_eq!(journal(Slot::Current).unwrap().books[0].name(), "Book1");
            assert_eq!(journal(Slot::Recovered).unwrap().books[0].name(), "Sales.xlsx");
            assert!(recovery::offer(page.session).is_some());
            store.keep_base(&key, &file).unwrap();
        }
        restore();
        for slot in [Slot::Current, Slot::Recovered] {
            println!("{slot:?}: {:?}", journal(slot).map(|j| j.lines()));
        }
        drop(page);

        // Honor the requested reload. In the control, recover the session once more by hand.
        let next = start();
        recovery::poll(next.session);
        next.settle();
        if recovery::offer(next.session).is_some() {
            next.session.command(recovery::RESTORE).unwrap();
            next.settle();
        }
        let books = query::OpenWorkbooksOf::decode(
            next.port.ask(query::OpenWorkbooksOf {}.request(), page::BUDGET).unwrap(),
        ).unwrap().body.workbooks;
        let mut contents = Vec::new();
        for book in books {
            next.session.operate(calc_skin::Operation::SwitchWorkbook { to: book.workbook }, None);
            next.settle();
            contents.push((next.shown(next.at(2, 1)), next.shown(next.at(3, 1))));
        }
        contents.sort();
        println!("blocked={blocked}, (A2, A3) after restart: {contents:?}");
        assert_eq!(contents, [(String::new(), "second".into()), ("first".into(), String::new())]);
    }
}
RS
args=()
while IFS= read -r lib; do args+=(--extern "$lib"); done < <(
    jq -r 'select(.reason == "compiler-artifact") | .target.name as $n |
        select($n | test("^(calc_host|calc_skin|calc_skin_host|dna_kit|dna_shell|dna_grid|dna_skin_runtime|dna_view_.*|leptos)$")) |
        .filenames[] | select(endswith(".rlib")) | "\($n)=\(.)"' "$out/recovery-build.json"
)
rustc --edition 2024 --test -L "dependency=$out/debug/deps" "${args[@]}" "$out/retry.rs" -o "$out/retry"
"$out/retry" --exact retry_after_partial_restore --nocapture
