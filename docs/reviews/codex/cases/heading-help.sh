#!/usr/bin/env bash
# Run the selected-cell suggestions inside a build-directory copy of the shell.
here=$(dirname "$(realpath "$0")")
source "$here/shell-case.sh"
while IFS= read -r lib; do args+=(--extern "$lib"); done < <(
    jq -r --arg host "$host" 'select(.reason == "compiler-artifact") | .target.name as $n |
        select($n | test("^(dna_formula_ui|dna_forms|calc_identity|web_sys)$")) |
        .filenames[] | select(contains("/\($host)/debug/deps/") and endswith(".rlib")) | "\($n)=\(.)"' "$out/recovery-build.json"
)
mkdir -p "$out/heading-help"
cp -R apps/dna-shell/src/. "$out/heading-help/"
if grep -q '^mod page;' apps/dna-shell/src/lib.rs; then
    sed "s@../tests/page/mod.rs@$tests/page/mod.rs@" apps/dna-shell/src/lib.rs >"$out/heading-help/lib.rs"
else
    printf '\n#[path = "%s/page/mod.rs"] mod page;\n' "$tests" >>"$out/heading-help/lib.rs"
fi
cat >>"$out/heading-help/workbook/find_box.rs" <<'RS'

#[test]
fn heading_help() {
    use calc_skin::{Change, Interest, ModelChange, Provenance, WorkbookPort, grid::Area, query::{Cells, Query}};
    use dna_kit::changes::{enter, submit};

    let page = crate::page::Page::open();
    let s = page.session;
    let edit = |changes| {
        submit(s, "Bird measurements", changes, || {}).unwrap();
        page.settle();
    };
    let a = page.at(1, 1);
    let b = page.at(2, 1);
    edit(vec![enter(a, "Height"), enter(b, "11")]);
    edit(vec![Change::Model(ModelChange::CreateTable {
        selected: Area(a, b), headers: true, style: None, name: Some("Birds".into()),
    })]);
    edit(vec![enter(page.at(1, 3), "=Birds[Height]+AVERAGE(23,35)"),
              enter(page.at(2, 3), "=Birds[Height]+29")]);

    let mut differences = Vec::new();
    for heading in ["Height", "Max(cm)", "Height(cm)", "Max (cm)"] {
        if heading != "Height" {
            edit(vec![enter(a, heading)]);
        }
        for (row, tail, want) in [(1, "AVERAGE(23,35)", Some("AVERAGE")), (2, "29", None)] {
            let at = page.at(row, 3);
            s.select_cell(at);
            page.settle();
            assert_eq!(s.active(), Some(at));
            let entry = s.active_entry().unwrap().input;
            assert_eq!(entry, format!("=Birds[{heading}]+{tail}"));
            let q = Cells { interest: Interest::Area(Area(at, at)) };
            let cell = Cells::decode(page.port.ask(q.request(), crate::page::BUDGET).unwrap()).unwrap().body.cells.remove(0);
            assert!(matches!(cell.shown.provenance, Provenance::Calculated { .. }));
            assert_eq!(cell.shown.value.display(), "40");
            let lines = at_hand(s, &s.summary().unwrap().sheets, &[]);
            let got = lines.iter().find(|l| l.hint.as_deref() == Some("Handbook"));
            let expected = want.map(|name| Do::Web(handbook_page(name).unwrap().url.into()));
            if let Some(name) = want {
                let typed = matching(name, search::found(s, &[], name), &s.summary().unwrap().sheets, &[]);
                assert!(typed.iter().any(|l| Some(&l.what) == expected.as_ref()));
            }
            if got.map(|l| &l.what) != expected.as_ref() {
                differences.push((entry, got.cloned(), expected));
            }
        }
    }
    assert!(differences.is_empty(), "{differences:#?}");
}
RS
run_case heading-help/lib workbook::find_box::heading_help
