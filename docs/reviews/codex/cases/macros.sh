#!/usr/bin/env bash
# From the DnaCalc root, use the existing in-memory macro workbook with a review fixture.
set -eu
casefile="$(dirname "$0")/${1:?give the case name}.txt"
out=${2:-$(mktemp -d)}
mkdir -p "$out"
packages=(-p calc-host-vba)
libs=(calc_host calc_host_vba calc_vba calc_macro_security calc_doc calc_value calc_func)
if [[ $1 == doughnut.rs || $1 == axis-cent.rs || $1 == reverse-bars.rs || $1 == line-dashes.rs || $1 == chart-ink.rs ]]; then
    packages+=(-p calc-chart-render)
    libs+=(calc_chart_render)
fi
cargo build --locked "${packages[@]}" --config 'profile.dev.package."*".opt-level=0' \
    --target-dir "$out" --message-format=json-render-diagnostics >"$out/macro-build.jsonl"
args=()
for lib in "${libs[@]}"; do
    rlib=$(jq -r --arg lib "$lib" 'select(.reason=="compiler-artifact" and .target.name==$lib) | .filenames[] | select(endswith(".rlib"))' "$out/macro-build.jsonl")
    args+=(--extern "$lib=$rlib")
done
# Rust cases supply their own in-memory workbook.
if [[ $1 == *.rs ]]; then
    if [[ $1 == chart-ink.rs ]]; then args+=(--test); fi
    rustc --edition 2024 -L "dependency=$out/debug/deps" "${args[@]}" -o "$out/macros" "$(dirname "$0")/$1"
    exec "$out/macros" "${@:3}"
fi
rustc --edition 2024 -L "dependency=$out/debug/deps" "${args[@]}" -o "$out/macros" - <<RS
#[allow(dead_code)]
#[path = "$PWD/crates/calc-host-vba/tests/ordinary_macros.rs"]
mod ordinary_macros;
fn main() {
    let cases = std::fs::read_to_string(std::env::args().nth(1).unwrap()).unwrap();
    let mut wrong = 0;
    for case in cases.split("\n# ") {
        let (head, body) = case.trim_start_matches("# ").split_once('\n').unwrap();
        let (name, expected) = head.split_once(" | ").unwrap();
        for backend in [calc_vba::Backend::Interpreter, calc_vba::Backend::Jit] {
            let actual = ordinary_macros::run_with("", body, backend);
            println!("{backend:?} {name}: {actual}, expected {expected}");
            wrong += usize::from(actual != expected);
        }
    }
    assert_eq!(wrong, 0);
}
RS
"$out/macros" "$casefile"
