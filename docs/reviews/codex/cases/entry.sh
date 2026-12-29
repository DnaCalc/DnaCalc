#!/usr/bin/env bash
# Run in the checkout under test. Keep the review case outside it if desired.
set -eu
out=${2:-$(mktemp -d)}
cargo build --locked --target-dir "$out" --config 'profile.dev.package."*".opt-level=0' -p calc-skin-host
deps="$out/debug/deps"
args=()
for lib in calc_host calc_skin calc_skin_host; do
    files=("$deps/lib$lib"-*.rlib)
    if [[ ${#files[@]} != 1 || ! -f ${files[0]} ]]; then
        echo "Expected one $lib build in $deps. Use a clean target directory." >&2
        exit 1
    fi
    args+=(--extern "$lib=${files[0]}")
done
rustc --edition 2024 --test -L "dependency=$deps" "${args[@]}" "$(dirname "$0")/entry.rs" -o "$out/entry"
"$out/entry" --exact "${1:?give the test name}" --nocapture
