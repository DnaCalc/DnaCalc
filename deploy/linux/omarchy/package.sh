#!/usr/bin/env bash
# Makes the release files of DNA Calc for Omarchy (docs/plan/OMARCHY.md) from the tarball that package-desktop.sh made.
# Nothing is published here.
#
#   deploy/linux/omarchy/package.sh DNA_CALC_TARBALL [OUT_DIR]        default OUT_DIR: target/omarchy
#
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

stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
tar -xzf "$made" -C "$stage"
mv "$stage/dna-calc-$version-linux-x64" "$stage/$name"
sed "s/@VERSION@/$version/g" "$here/README-package.txt" > "$stage/$name/share/doc/dna-calc/README"
tarball "$stage" "$name" "$out/$name.tar.gz"

sum=$(sha256sum "$out/$name.tar.gz" | cut -d' ' -f1)
sed "s/^sha256sums=.*/sha256sums=('$sum')/" "$here/PKGBUILD" > "$out/PKGBUILD"
docker run --rm -v "$out:/out" -v "$here/in-arch.sh:/in-arch.sh:ro" ${DNACALC_DOCKER_ARGS:-} "${DNACALC_ARCH_IMAGE:-archlinux:base-devel}" bash /in-arch.sh
(cd "$out" && sha256sum "$name.tar.gz" ./*.pkg.tar.zst | sed 's: \./: :' | tee SHA256SUMS)
