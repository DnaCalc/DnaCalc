#!/usr/bin/env bash
# The test drives private What-if handlers in a build-directory copy of the view.
set -eu
name=${1:?Give the test name and optionally a build directory}
here=$(dirname "$(realpath "$0")")
source "$here/shell-case.sh" "${2:-}"
mkdir -p "$out/view"
cp -R apps/dna-view-whatif/src/. "$out/view/"
printf '\n#[path = "%s/page/mod.rs"] mod page;\n' "$tests" >>"$out/view/lib.rs"
printf '\n#[path = "%s/scenarios.rs"] mod review;\n' "$here" >>"$out/view/table.rs"
run_case view/lib "table::review::$name"
