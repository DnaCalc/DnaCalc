#!/usr/bin/env bash
# Builds the Linux packages of DNA Calc with its window (dc-icq4.3): a .deb and a tarball made from the same files.
# Nothing is published or signed here (the owner's step).
#
#   deploy/linux/package-desktop.sh [OUT_DIR]        default OUT_DIR: target/linux-packages
#
# It links the system's GTK 3 and WebKitGTK 4.1, so it is built on the oldest system it is to run on: a build on Ubuntu
# 24.04 runs there and on later ones. Needs: libwebkit2gtk-4.1-dev, jq, imagemagick, dpkg-dev, fakeroot, and
# Excel-DNA's files: run `migration/linux-addins.sh build exceldna` first.
# DNACALC_CALC_PAGE names a page block that is there already (package.sh leaves one in its OUT_DIR); else it is built.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
cd "$root"
. "$here/common.sh"
out=${1:-target/linux-packages}
# A fork needs a name, updates and folders of its own (crates/calc-identity).
cargo xtask package identity
mkdir -p "$out"
out=$(realpath "$out")
target=x86_64-unknown-linux-gnu
version=$(cargo metadata --locked --no-deps --format-version 1 | jq -r '.packages[] | select(.name=="dna-calc-desktop") | .version')
commit=$(git rev-parse --short=12 HEAD)
excel_dna=$(excel_dna_files)
build=${CARGO_TARGET_DIR:-target/pkg}

mkdir -p "$build"
shorten_paths "$(realpath "$build")"
block=$(page_block "$out")
# An installed program knows a newer one by the number of commits; a clone without the whole history would count too few.
if [ "$(git rev-parse --is-shallow-repository)" != false ]; then
  echo "package-desktop.sh: this clone lacks the whole history: git fetch --unshallow" >&2
  exit 1
fi
DNACALC_BUILD=$(git rev-list --count HEAD)
export DNACALC_BUILD DNACALC_CALC_PAGE=$block
program=(-p dna-calc-desktop --features dna-calc-desktop/window)
# DNACALC_TUNED=1: record the calculation at work first, and let the compiler use it (`cargo xtask tuned`). A faster
# program from a build that takes twice as long.
if [ -n "${DNACALC_TUNED:-}" ]; then
  cargo xtask tuned --target "$target" --out "$out/recording.profdata" -- "${program[@]}"
  export RUSTFLAGS="${RUSTFLAGS:-} -Cprofile-use=$out/recording.profdata"
  program+=(-p calc-hosting-ffi -p model-drive)
fi
cargo build --locked --release "${program[@]}" --target "$target" --target-dir "$build"

stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
name=dna-calc-$version-linux-x64
dir=$stage/$name
id=com.dnakode.dnacalc
install -D -m 0755 "$build/$target/release/dna-calc-desktop" "$dir/bin/dna-calc"
strip --strip-unneeded "$dir/bin/dna-calc"
install -D -m 0644 "$here/$id.desktop" "$dir/share/applications/$id.desktop"
# The icon file's pictures, each in the folder of its size.
convert apps/dna-calc-desktop/icon/calc.ico "$stage/icon-%d.png"
for icon in "$stage"/icon-*.png; do
  size=$(identify -format %w "$icon")
  install -D -m 0644 "$icon" "$dir/share/icons/hicolor/${size}x$size/apps/$id.png"
done
install -D -m 0644 apps/dna-strand/icons/dna-calc.svg "$dir/share/icons/hicolor/scalable/apps/$id.svg"
doc=$dir/share/doc/dna-calc
install -D -m 0644 LICENSE "$doc/copyright"
install -D -m 0644 -t "$dir/share/dna-calc/first-addin" docs/guide/linux/first-addin/*
install -D -m 0644 -t "$dir/share/dna-calc/excel-dna" "$excel_dna"/*
sed "s/@VERSION@/$version/g" "$here/README-desktop.txt" > "$doc/README"
notices dna-calc-desktop "$target" --features dna-calc-desktop/window > "$doc/THIRD-PARTY-NOTICES.txt"
printf 'dna-calc %s\ncommit %s\ntarget %s\n' "$version" "$commit" "$target" > "$doc/BUILD"
chmod 0644 "$doc"/{README,THIRD-PARTY-NOTICES.txt,BUILD}

tarball "$stage" "$name" "$out/$name.tar.gz"

deb=$stage/deb
mkdir -p "$deb/DEBIAN" "$stage/debian"
cp -a "$dir" "$deb/usr"
# The libraries it links, in the versions its symbols need.
printf 'Source: dna-calc\n\nPackage: dna-calc\nArchitecture: amd64\n' > "$stage/debian/control"
depends=$(cd "$stage" && dpkg-shlibdeps -O deb/usr/bin/dna-calc 2>/dev/null | sed -n 's/^shlibs:Depends=//p')
cat > "$deb/DEBIAN/control" <<C
Package: dna-calc
Version: $version
Section: editors
Priority: optional
Architecture: amd64
Installed-Size: $(du -sk "$deb/usr" | cut -f1)
Depends: $depends
Maintainer: DNA Kode, Inc. <noreply@dnakode.com>
Homepage: https://dnacalc.com
Description: Spreadsheet program for Excel workbooks
 Opens, calculates, edits and saves Excel workbooks (.xlsx, .xlsm, .xlsb) with
 the DNA Calc engine, and runs their VBA macros when you allow it.
C
fakeroot dpkg-deb --root-owner-group -Zxz -b "$deb" "$out/dna-calc_${version}_amd64.deb" >/dev/null
(cd "$out" && sha256sum "$name.tar.gz" "dna-calc_${version}_amd64.deb" | tee SHA256SUMS-desktop)
