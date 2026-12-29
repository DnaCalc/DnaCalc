#!/usr/bin/env bash
# Drive the Board's own reader and edit handlers in a build-directory copy of the view.
set -eu
case ${1:-} in
    headers|filter|month) name=$1; shift ;;
    *) name=headers ;;
esac
here=$(dirname "$(realpath "$0")")
source "$here/shell-case.sh"
mkdir -p "$out/board"
cp -R apps/dna-view-board/src/. "$out/board/"
printf '\n#[path = "%s/page/mod.rs"] mod page;\n' "$tests" >>"$out/board/lib.rs"
printf '\n#[path = "%s/board.rs"] mod review;\n' "$here" >>"$out/board/lib.rs"
run_case board/lib "review::$name"
