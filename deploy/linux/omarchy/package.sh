#!/usr/bin/env bash
# Makes the release files of DNA Calc for Omarchy (docs/plan/OMARCHY.md) from the two tarballs of DNA Calc for Linux, so that both
# releases have the same programs. Nothing is compiled or published here.
#
#   deploy/linux/omarchy/package.sh DNA_CALC_TARBALL DNACALC_TARBALL [OUT_DIR]        default OUT_DIR: target/omarchy
#
# The first is from package-desktop.sh and the second from package.sh, built from one commit.
# It writes the tarball that PKGBUILD downloads, puts its checksum into a copy of PKGBUILD, and builds and tries the Arch
# package in a clean Arch container. Needs Docker.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../../.." && pwd)
app=$(realpath -e "${1:?the tarball of package-desktop.sh}")
runner=$(realpath -e "${2:?the tarball of package.sh}")
cd "$root"
. deploy/linux/common.sh
out=${3:-target/omarchy}
mkdir -p "$out"
out=$(realpath "$out")
version=$(sed -n 's/^pkgver=//p' "$here/PKGBUILD")
name=dna-calc-omarchy-$version-linux-x64

stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
tar -xzf "$app" -C "$stage"
tar -xzf "$runner" -C "$stage"
runner=$stage/dnacalc-$version
mv "$stage/dna-calc-$version-linux-x64" "$stage/$name"
doc=$stage/$name/share/doc/dna-calc
commit() { sed -n 's/^commit //p' "$1"; }
[ "$(commit "$doc/BUILD")" = "$(commit "$runner/BUILD")" ] || { echo "the two programs are from different commits" >&2; exit 1; }
install -m 0755 "$runner/dnacalc" "$stage/$name/bin/dnacalc"
install -m 0644 "$here/com.dnakode.dnacalc.terminal.desktop" "$stage/$name/share/applications/"
install -D -m 0644 deploy/agent-skill/dnacalc/SKILL.md "$stage/$name/share/dna-calc/agent-skill/dnacalc/SKILL.md"
install -m 0644 "$runner/THIRD-PARTY-NOTICES.txt" "$doc/THIRD-PARTY-NOTICES-dnacalc.txt"
sed "s/@VERSION@/$version/g" "$here/README-package.txt" > "$doc/README"
tarball "$stage" "$name" "$out/$name.tar.gz"

sum=$(sha256sum "$out/$name.tar.gz" | cut -d' ' -f1)
sed "s/^sha256sums=.*/sha256sums=('$sum')/" "$here/PKGBUILD" > "$out/PKGBUILD"
docker run --rm -v "$out:/out" -v "$here/in-arch.sh:/in-arch.sh:ro" ${DNACALC_DOCKER_ARGS:-} "${DNACALC_ARCH_IMAGE:-archlinux:base-devel}" bash /in-arch.sh
(cd "$out" && sha256sum "$name.tar.gz" ./*.pkg.tar.zst | sed 's: \./: :' | tee SHA256SUMS)
