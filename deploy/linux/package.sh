#!/usr/bin/env bash
# Builds the Linux packages of the `dnacalc` runner (dc-icq4.2): a release tarball and a .deb made
# from the same files. The program with a window has its own (package-desktop.sh). Nothing is published or signed here (the owner's step).
#
#   deploy/linux/package.sh [OUT_DIR]        default OUT_DIR: target/linux-packages
#
# It needs glibc 2.31 (2020) and nothing else, so it runs on every common distribution. It was a static executable until
# 25 December 2026: one of those cannot open a shared library, which an add-in built for Linux is.
# Needs: cargo-zigbuild and zig (pip install cargo-zigbuild ziglang), jq, dpkg-dev, fakeroot, and Excel-DNA's files:
# run `migration/linux-addins.sh build exceldna` first.
# Version: the Cargo workspace version (no scheme of its own; release streams are dc-ysl.11).
# Names follow the Windows zips (`DNA-Calc-<version>-win-x64.zip`, apps/PACKAGING.md):
#   dnacalc-<version>-linux-x64.tar.gz, dnacalc_<version>_amd64.deb
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
cd "$root"
. "$here/common.sh"
out=${1:-target/linux-packages}
target=x86_64-unknown-linux-gnu
version=$(cargo metadata --locked --no-deps --format-version 1 | jq -r '.packages[] | select(.name=="dnacalc") | .version')
commit=$(git rev-parse --short=12 HEAD)
excel_dna=$(excel_dna_files)

mkdir -p "$out"
mkdir -p target/pkg
shorten_paths "$(realpath target/pkg)"
block=$(page_block "$out")
DNACALC_CALC_PAGE=$block \
  cargo zigbuild --locked --release -p dnacalc --target "$target.2.31" --target-dir target/pkg
bin=target/pkg/$target/release/dnacalc

stage=$out/stage
rm -rf "$stage" && mkdir -p "$stage/dnacalc-$version"
dir=$stage/dnacalc-$version
install -m 0755 "$bin" "$dir/dnacalc"
install -m 0644 LICENSE "$dir/LICENSE"
sed "s/@VERSION@/$version/g" "$here/README.txt" > "$dir/README.txt"
chmod 0644 "$dir/README.txt"
notices dnacalc "$target" > "$dir/THIRD-PARTY-NOTICES.txt"
printf 'dnacalc %s\ncommit %s\ntarget %s\n' "$version" "$commit" "$target" > "$dir/BUILD"

install -D -m 0644 -t "$dir/excel-dna" "$excel_dna"/*

tarball=dnacalc-$version-linux-x64.tar.gz
tarball "$stage" "dnacalc-$version" "$out/$tarball"

# The .deb from the same files: /usr/bin/dnacalc, /usr/share/doc/dnacalc/{copyright,README,notices}.
deb=$stage/deb
mkdir -p "$deb/DEBIAN" "$deb/usr/bin" "$deb/usr/share/doc/dnacalc"
install -m 0755 "$dir/dnacalc" "$deb/usr/bin/dnacalc"
install -m 0644 "$dir/LICENSE" "$deb/usr/share/doc/dnacalc/copyright"
install -m 0644 "$dir/README.txt" "$deb/usr/share/doc/dnacalc/README"
install -m 0644 "$dir/THIRD-PARTY-NOTICES.txt" "$deb/usr/share/doc/dnacalc/THIRD-PARTY-NOTICES.txt"
install -D -m 0644 -t "$deb/usr/share/dnacalc/excel-dna" "$dir/excel-dna"/*
size=$(du -sk "$deb/usr" | cut -f1)
cat > "$deb/DEBIAN/control" <<C
Package: dnacalc
Version: $version
Section: utils
Priority: optional
Architecture: amd64
Installed-Size: $size
Depends: libc6 (>= 2.31)
Maintainer: DNA Kode, Inc. <noreply@dnakode.com>
Homepage: https://dnacalc.com
Description: DNA Calc headless workbook runner
 Opens an Excel workbook, recalculates it with the DNA Calc engine, compares the
 result with the values the file cached, reads and writes cells and runs the
 file's VBA macros.
C
fakeroot dpkg-deb --root-owner-group -Zxz -b "$deb" "$out/dnacalc_${version}_amd64.deb" >/dev/null
rm -rf "$stage"
(cd "$out" && sha256sum "$tarball" "dnacalc_${version}_amd64.deb" | tee SHA256SUMS)
