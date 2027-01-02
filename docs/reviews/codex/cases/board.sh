#!/usr/bin/env bash
# Drive the Board's own reader and edit handlers in a build-directory copy of the view.
set -eu
case ${1:-} in
    headers|filter|month|tags) name=$1; shift ;;
    *) name=headers ;;
esac
here=$(dirname "$(realpath "$0")")
source "$here/shell-case.sh"
mkdir -p "$out/board"
cp -R apps/dna-view-board/src/. "$out/board/"
if grep -q '^mod page;' apps/dna-view-board/src/lib.rs; then
    sed "s@../../dna-shell/tests/page/mod.rs@$tests/page/mod.rs@" apps/dna-view-board/src/lib.rs >"$out/board/lib.rs"
else
    printf '\n#[path = "%s/page/mod.rs"] mod page;\n' "$tests" >>"$out/board/lib.rs"
fi
if [[ $name == tags ]]; then
    printf '\n#[path = "%s/card-tags.rs"] mod review;\n' "$here" >>"$out/board/figures.rs"
    run_case board/lib figures::review::tags
else
    printf '\n#[path = "%s/board.rs"] mod review;\n' "$here" >>"$out/board/lib.rs"
    run_case board/lib "review::$name"
fi
