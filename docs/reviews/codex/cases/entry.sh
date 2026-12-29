#!/usr/bin/env bash
# Run in the checkout under test. Keep the review case outside it if desired.
set -eu
out=${2:-$(mktemp -d)}
mkdir -p "$out"
cargo build --locked --target-dir "$out" --config 'profile.dev.package."*".opt-level=0' -p calc-skin-host \
    --message-format=json-render-diagnostics >"$out/entry-build.jsonl"
deps="$out/debug/deps"
args=()
for lib in calc_host calc_skin calc_skin_host calc_xll_values; do
    rlib=$(jq -r --arg lib "$lib" 'select(.reason=="compiler-artifact" and .target.name==$lib) | .filenames[] | select(endswith(".rlib"))' "$out/entry-build.jsonl")
    args+=(--extern "$lib=$rlib")
done
rustc --edition 2024 --test -L "dependency=$deps" "${args[@]}" "$(dirname "$0")/entry.rs" -o "$out/entry"
"$out/entry" --exact "${1:?give the test name}" --nocapture
