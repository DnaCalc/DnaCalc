#!/usr/bin/env bash
# Run by package.sh as root in a clean Arch container: builds the package from /out/PKGBUILD as a user, checks it,
# installs it with what it depends on and starts the program.
set -euo pipefail
pacman -Syu --noconfirm --needed namcap >/dev/null
useradd -m builder
install -d -o builder /build
cp /out/PKGBUILD /out/dna-calc-omarchy-*.tar.gz /build/
chown -R builder /build
cd /build
as_builder() { runuser -u builder -- "$@"; }
# The program is not compiled here, so what it needs is installed with the package and not before.
as_builder makepkg --nodeps --force
as_builder makepkg --printsrcinfo > /out/.SRCINFO
package=$(as_builder makepkg --packagelist)
namcap PKGBUILD "$package"
pacman -U --noconfirm "$package" >/dev/null
missing=$(ldd /usr/bin/dna-calc | grep 'not found' || true)
[ -z "$missing" ] || { echo "$missing" >&2; exit 1; }
dna-calc --version
dna-calc --desktop
dnacalc --version
# Where both programs look for what a Windows add-in needs.
test -f /usr/share/dna-calc/excel-dna/ExcelDna.Host.Linux.so
cp "$package" /out/
