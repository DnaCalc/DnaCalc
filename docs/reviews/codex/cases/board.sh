#!/usr/bin/env bash
# Drive the Board's own reader and edit handlers in a build-directory copy of the view.
set -eu
case ${1:-} in
    headers|filter|month|tags|visits|column) name=$1; shift ;;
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
if [[ $name == visits ]]; then
    # Keep the button's existing closures so the native test can press it and read the panel.
    sed '/^    move || link.get().map(|link| {/i\    review::capture(open, name, add, found);' \
        apps/dna-view-board/src/links.rs >"$out/board/links.rs"
    printf '\n#[path = "%s/card-visits.rs"] mod review;\n' "$here" >>"$out/board/links.rs"
    run_case board/lib links::review::visits
elif [[ $name == tags || $name == column ]]; then
    printf '\n#[path = "%s/card-%s.rs"] mod review;\n' "$here" "$name" >>"$out/board/figures.rs"
    run_case board/lib "figures::review::$name"
else
    printf '\n#[path = "%s/board.rs"] mod review;\n' "$here" >>"$out/board/lib.rs"
    run_case board/lib "review::$name"
fi
