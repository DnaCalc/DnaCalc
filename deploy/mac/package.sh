#!/usr/bin/env bash
# Builds DNA Calc for a Mac with Apple silicon: "DNA Calc.app" and a disk image to install it from.
# It is signed for this Mac only ("ad hoc"). Signing with a certificate and publishing are the owner's steps.
#
#   deploy/mac/package.sh [OUT_DIR]        default OUT_DIR: target/mac-packages
#
# Needs: Apple's command line tools, jq, and the wasm-bindgen of Cargo.lock (docs/plan/MAC_PLAN.md, section 2).
# DNACALC_CALC_PAGE names a page block that is there already; else it is built, which needs 11 GB of memory.
# DNACALC_NO_DMG=1 leaves the disk image out, where hdiutil is not allowed.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
cd "$root"
. deploy/linux/common.sh
out=${1:-target/mac-packages}
mkdir -p "$out"
out=$(cd "$out" && pwd)
target=aarch64-apple-darwin
build=${CARGO_TARGET_DIR:-target/pkg}
mkdir -p "$build"
build=$(cd "$build" && pwd)
version=$(cargo metadata --locked --no-deps --format-version 1 | jq -r '.packages[] | select(.name=="dna-calc-desktop") | .version')
commit=$(git rev-parse --short=12 HEAD)
[ -z "$(git status --porcelain --untracked-files=no)" ] || commit="$commit, with changes"

shorten_paths "$build"
block=$(page_block "$out")
export MACOSX_DEPLOYMENT_TARGET=14.0
# Rust 1.94 strips the compiler's own plugins (proc macros) so that macOS 27 refuses to load them ("mis-aligned LINKEDIT
# string pool"), and the build stops with "can't find crate". Apple's strip does the finished program below.
export CARGO_PROFILE_RELEASE_STRIP=none
DNACALC_CALC_PAGE=$block \
  cargo build --locked --release -p dna-calc-desktop --features window --target "$target" --target-dir "$build"

stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
app="$stage/DNA Calc.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
sed "s/@VERSION@/$version/g" "$here/Info.plist" > "$app/Contents/Info.plist"
plutil -lint -s "$app/Contents/Info.plist"
install -m 0755 "$build/$target/release/dna-calc-desktop" "$app/Contents/MacOS/dna-calc-desktop"
strip -x "$app/Contents/MacOS/dna-calc-desktop"

# The program carries its page as it is, so this looks through both: neither may name a folder of the builder's home, as
# their error messages do without `shorten_paths`. A page that was made on another computer may name folders of that one.
home=$(printf '%s' "${HOME%/}" | sed 's/[][\\.*^$+?(){}|]/\\&/g')
if [ -n "$home" ]; then
  LC_ALL=C grep -aoE "$home/[[:alnum:]_./+-]*" "$app/Contents/MacOS/dna-calc-desktop" > "$stage/own-folders" || [ $? = 1 ]
  if [ -s "$stage/own-folders" ]; then
    echo "ERROR: the program or its page names $(wc -l < "$stage/own-folders" | tr -d ' ') times a folder of this computer, such as" >&2
    sort -u "$stage/own-folders" | sed -n 1,5p >&2
    exit 1
  fi
fi

# The icon, drawn from the SVG in each size a Mac asks for.
set=$stage/icon.iconset
mkdir "$set"
sips -s format png -z 1024 1024 apps/dna-strand/icons/dna-calc-mac.svg --out "$stage/icon.png" >/dev/null
for size in 16 32 128 256 512; do
  sips -z $size $size "$stage/icon.png" --out "$set/icon_${size}x$size.png" >/dev/null
  sips -z $((size * 2)) $((size * 2)) "$stage/icon.png" --out "$set/icon_${size}x$size@2x.png" >/dev/null
done
iconutil -c icns -o "$app/Contents/Resources/DNA Calc.icns" "$set"

cp LICENSE "$app/Contents/Resources/LICENSE.txt"
notices dna-calc-desktop "$target" --features dna-calc-desktop/window > "$app/Contents/Resources/THIRD-PARTY-NOTICES.txt"
printf 'dna-calc %s\ncommit %s\ntarget %s\n' "$version" "$commit" "$target" > "$app/Contents/Resources/BUILD.txt"

# The same protection and permissions as with the owner's certificate (sign.sh), so that what is tried is what people get.
codesign --force --options runtime --entitlements "$here/entitlements.plist" --sign - "$app"
codesign --verify --strict "$app"
rm -rf "$out/DNA Calc.app"
cp -R "$app" "$out/DNA Calc.app"
echo "$out/DNA Calc.app"

if [ -z "${DNACALC_NO_DMG:-}" ]; then
  image=$out/DNA-Calc-$version-macos-arm64.dmg
  folder=$stage/image
  mkdir "$folder"
  cp -R "$app" "$folder/"
  ln -s /Applications "$folder/Applications"
  hdiutil create -quiet -volname "DNA Calc" -srcfolder "$folder" -format UDZO -ov "$image"
  (cd "$out" && shasum -a 256 "$(basename "$image")" | tee SHA256SUMS)
fi
