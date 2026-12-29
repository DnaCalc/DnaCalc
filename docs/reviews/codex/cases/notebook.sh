#!/usr/bin/env bash
# Run from the checkout under test, with the same page and carrier as dna-shell's session tests.
set -eu
name=${1:?give the test name}
shift
here=$(dirname "$(realpath "$0")")
source "$here/shell-case.sh"
{
    echo "#[path=\"$tests/page/mod.rs\"] mod page;"
    cat "$here/notebook.rs"
} >"$out/notebook.rs"
run_case notebook "$name"
