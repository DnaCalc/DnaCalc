#!/usr/bin/env bash
# Add the review to a build-directory copy, so it can use the map's own reader and recorder.
set -eu
here=$(dirname "$(realpath "$0")")
source "$here/shell-case.sh"
mkdir -p "$out/map"
cp -R apps/dna-view-map/src/. "$out/map/"
printf '\n#[path = "%s/page/mod.rs"] mod page;\n' "$tests" >>"$out/map/lib.rs"
printf '\n#[path = "%s/map.rs"] mod review;\n' "$here" >>"$out/map/levels.rs"
run_case map/lib levels::review::paused_recording
