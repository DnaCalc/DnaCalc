#!/usr/bin/env bash
# Run from DnaCalc. Reuse the project's own workbook, VBA injector and click driver.
set -eu
out=${1:-$(mktemp -d)}
cargo build --locked --target-dir "$out" --config 'profile.dev.package."*".opt-level=0' -p calc-skin-host
d="$out/debug/deps"
export CARGO_MANIFEST_DIR="$PWD/crates/calc-skin-host"
tests="$CARGO_MANIFEST_DIR/tests"
# Resolve the fixture includes where the original test lives. Write only to the build directory.
sed "s@\"\.\./\.\./@\"$tests/../../@g" "$tests/macro_pause.rs" >"$out/button.rs"
cat >>"$out/button.rs" <<'RS'

#[test]
fn punctuation_in_an_action() {
    for mark in ["?", "!"] {
        let module = format!(r#"Sub Make()
 With ActiveSheet.Buttons.Add(20, 20, 90, 24)
  .Name = "Go"
  .OnAction = ThisWorkbook.Name & "!'MarkIt ""{mark}""'"
  Range("B1").Value = .OnAction
 End With
End Sub
Sub MarkIt(ByVal arg As String)
 Range("A1").Value = arg
End Sub
"#);
        let bench = Bench::trusted(&module, "", "");
        bench.start("Make");
        bench.settle();
        assert!(bench.failures().is_empty());
        let click = bench.use_object("Go", ObjectUse::Press);
        println!("{mark}  OnAction={}  click={:?}  A1={:?}",
            bench.cell(1, 2), click.map(|_| ()), bench.cell(1, 1));
        assert_eq!(bench.cell(1, 1), mark);
    }
}
RS
args=()
for lib in calc_host calc_host_vba calc_doc calc_doc_model calc_vba calc_func calc_skin calc_skin_host miniz_oxide cfb; do
    files=("$d/lib$lib"-*.rlib)
    args+=(--extern "$lib=${files[0]}")
done
rustc --edition 2024 --test -L "dependency=$d" "${args[@]}" "$out/button.rs" -o "$out/button"
"$out/button" --exact punctuation_in_an_action --nocapture
