#!/bin/sh
# Makes the kit for one round of an update on a Windows computer (docs/architecture/APP_UPDATES.md, "A trial on Windows").
# Usage: update-trial.sh <DNA Calc's page, from `cargo xtask package onecalc`: calc-page.block> <out>
#
# The two programs are built as those for people, with a throwaway key and a site on the computer itself, so that they
# neither look at dnacalc.com nor take anything that is signed for people. minisign has to be on the PATH.
# On Linux cargo-xwin makes the Windows programs, on Windows (Git's shell) cargo itself.
set -eu
page=$(realpath "$1") out=$(realpath -m "$2")
here=$(dirname "$(realpath "$0")") root=$(realpath "$(dirname "$0")/../..")
product=dna-calc-windows-x64 target=x86_64-pc-windows-msvc
[ ! -e "$out" ] || { echo "update-trial.sh: $out is there already" >&2; exit 1; }
cd "$root"
case $(uname) in
  MINGW* | MSYS*) cargo=cargo page=$(cygpath -m "$page") ;;
  *) cargo="cargo xwin" ;;
esac
keys=$(mktemp -d)
trap 'rm -rf "$keys"' EXIT
minisign -G -E -W -p "$keys/trial.pub" -s "$keys/trial.key" >/dev/null
key=$(tail -n 1 "$keys/trial.pub" | tr -d '\r')
for which in old new; do
  # A trial's builds are compared with each other only.
  [ $which = old ] && build=1 || build=2
  echo "update-trial.sh: $which, build $build"
  RUSTFLAGS="-C target-feature=+crt-static" DNACALC_CALC_PAGE=$page DNACALC_BUILD=$build \
    DNACALC_TRIAL_UPDATE_KEY=$key DNACALC_TRIAL_UPDATE_SITE=http://localhost:8099/updates/ \
    $cargo build --release --locked --target $target -p dna-calc-desktop -p calc-xll-shim
  mkdir -p "$out/$which"
  cp "target/$target/release/dna-calc-desktop.exe" "$out/$which/"
  cp "target/$target/release/xlcall32.dll" "$out/$which/XLCALL32.DLL"
  cp LICENSE "$out/$which/LICENSE"
  echo "A trial of DNA Calc's updates, build $build. Not for people." >"$out/$which/README.txt"
done
site=$out/updates/$product
cargo xtask package update --trial --product $product --new "$out/new" --old "$out/old" --out "$site" \
  --note "This is the trial's new version" --note "Its README.txt names the later build"
minisign -S -s "$keys/trial.key" -m "$site/release.json" >/dev/null
cargo xtask package update-check --product $product --out "$site" --old "$out/old" --key "$key"
mkdir -p "$out/books"
for book in One Two; do cp crates/calc-doc/tests/fixtures/cdoc_m1_2/extent.xlsx "$out/books/$book.xlsx"; done
cp "$here/Try-Update.ps1" "$out/"
echo "update-trial.sh: $out"
