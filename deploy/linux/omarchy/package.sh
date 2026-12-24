#!/usr/bin/env bash
# Makes the release files of DNA Calc for Omarchy (docs/plan/OMARCHY.md) from the tarball that package-desktop.sh made, and
# builds `dnacalc`, the program for the terminal, beside it. Nothing is published here.
#
#   deploy/linux/omarchy/package.sh DNA_CALC_TARBALL [OUT_DIR]        default OUT_DIR: target/omarchy
#
# `dnacalc` has no page in it: its `serve` is for other systems, and here there is a window.
# It writes the tarball that PKGBUILD downloads, puts its checksum into a copy of PKGBUILD, and builds and tries the Arch
# package in a clean Arch container. Needs Docker.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../../.." && pwd)
made=$(realpath -e "${1:?the tarball of package-desktop.sh}")
cd "$root"
. deploy/linux/common.sh
out=${2:-target/omarchy}
mkdir -p "$out"
out=$(realpath "$out")
version=$(sed -n 's/^pkgver=//p' "$here/PKGBUILD")
name=dna-calc-omarchy-$version-linux-x64

target=x86_64-unknown-linux-gnu
cargo build --locked --release -p dnacalc --target "$target" --target-dir target/pkg

stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
tar -xzf "$made" -C "$stage"
mv "$stage/dna-calc-$version-linux-x64" "$stage/$name"
install -m 0755 "target/pkg/$target/release/dnacalc" "$stage/$name/bin/dnacalc"
strip --strip-unneeded "$stage/$name/bin/dnacalc"
install -m 0644 "$here/com.dnakode.dnacalc.terminal.desktop" "$stage/$name/share/applications/"
install -D -m 0644 deploy/agent-skill/dnacalc/SKILL.md "$stage/$name/share/dna-calc/agent-skill/dnacalc/SKILL.md"
notices dnacalc "$target" > "$stage/$name/share/doc/dna-calc/THIRD-PARTY-NOTICES-dnacalc.txt"
chmod 0644 "$stage/$name/share/doc/dna-calc/"*
sed "s/@VERSION@/$version/g" "$here/README-package.txt" > "$stage/$name/share/doc/dna-calc/README"
tarball "$stage" "$name" "$out/$name.tar.gz"

sum=$(sha256sum "$out/$name.tar.gz" | cut -d' ' -f1)
sed "s/^sha256sums=.*/sha256sums=('$sum')/" "$here/PKGBUILD" > "$out/PKGBUILD"
docker run --rm -v "$out:/out" -v "$here/in-arch.sh:/in-arch.sh:ro" ${DNACALC_DOCKER_ARGS:-} "${DNACALC_ARCH_IMAGE:-archlinux:base-devel}" bash /in-arch.sh
(cd "$out" && sha256sum "$name.tar.gz" ./*.pkg.tar.zst | sed 's: \./: :' | tee SHA256SUMS)
