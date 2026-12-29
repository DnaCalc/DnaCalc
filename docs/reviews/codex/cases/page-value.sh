#!/usr/bin/env bash
# Run from the root of the checkout under test. Use its in-memory C API stand-in.
set -eu
out=${1:-$(mktemp -d)}
mkdir -p "$out"
cargo build --locked --target-dir "$out" \
    -p calc-xll-page -p calc-host -p calc-skin-host --message-format=json-render-diagnostics >"$out/page-build.jsonl"
args=()
for lib in calc_host calc_skin_host calc_fml calc_func calc_value calc_xll_values calc_xll_page; do
    rlib=$(jq -r --arg lib "$lib" 'select(.reason=="compiler-artifact" and .target.name==$lib) | .filenames[] | select(endswith(".rlib"))' "$out/page-build.jsonl")
    args+=(--extern "$lib=$rlib")
done
src=$PWD/crates/calc-xll-page/src
{
    echo 'pub use calc_xll_page::*;'
    echo "#[path=\"$src/wire.rs\"] mod wire;"
    echo 'mod tests {'
    cat "$src/tests.rs" "$(dirname "$0")/page-value.rs"
    echo '}'
} | rustc --edition 2024 --test -L "dependency=$out/debug/deps" "${args[@]}" - -o "$out/page-value"
"$out/page-value" --exact tests::page_value --nocapture
