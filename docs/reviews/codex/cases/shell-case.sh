#!/usr/bin/env bash
# Shared by the native cases that need dna-shell's Page and the real workbook service.
set -eu
out=${1:-$(mktemp -d)}
mkdir -p "$out"
export CARGO_MANIFEST_DIR="$PWD/apps/dna-shell"
tests="$CARGO_MANIFEST_DIR/tests"
# Keep the view's serde libraries separate from those built for compiler plugins.
host=$(rustc -vV | sed -n 's/^host: //p')
cargo test --locked --target-dir "$out" --target "$host" --config 'profile.dev.package."*".opt-level=0' \
    -p dna-shell --test recovery --no-run --message-format=json >"$out/recovery-build.json"
args=()
while IFS= read -r lib; do args+=(--extern "$lib"); done < <(
    jq -r --arg host "$host" 'select(.reason == "compiler-artifact") | .target.name as $n |
        select($n | test("^(calc_host|calc_skin|calc_skin_host|dna_kit|dna_shell|dna_grid|dna_formula_ui|dna_skin_runtime|dna_view_.*|leptos|any_spawner|serde|serde_json)$")) |
        .filenames[] | select(contains("/\($host)/debug/deps/") and endswith(".rlib")) | "\($n)=\(.)"' "$out/recovery-build.json"
)
run_case() {
    rustc --edition 2024 --test --target "$host" -L "dependency=$out/$host/debug/deps" \
        -L "dependency=$out/debug/deps" "${args[@]}" "$out/$1.rs" -o "$out/$1"
    "$out/$1" --exact "$2" --nocapture
}
