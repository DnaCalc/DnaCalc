#!/usr/bin/env bash
# Makes the installers for tools/release/Try-OneFolder.ps1 from small stand-in programs, on Linux:
#   ide-alone.msi    the IDE alone, whose programs have a newer version than those in DNA Calc's
#   dna-calc.msi     what `cargo xtask package installer` makes of a package with the IDE
#   dna-calc-compares.msi   the same without REINSTALLMODE, to see whether it is needed
# Needs wixl, msitools and gcc-mingw-w64-x86-64. Each program says its own name and version.
#   tools/release/stand-ins/make.sh OUT
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../../.." && pwd)
mkdir -p "$1"
out=$(cd "$1" && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

# program FILE VERSION: 1.2.3.4
program() {
    mkdir -p "$(dirname "$1")"
    local name; name=$(basename "$1")
    printf '#include <stdio.h>\nint main(void){puts("%s %s");return 0;}\n' "$name" "$2" > "$work/p.c"
    printf '1 VERSIONINFO\nFILEVERSION %s\nPRODUCTVERSION %s\nBEGIN\nBLOCK "StringFileInfo"\nBEGIN\nBLOCK "040904b0"\nBEGIN\nVALUE "FileVersion", "%s"\nEND\nEND\nBLOCK "VarFileInfo"\nBEGIN\nVALUE "Translation", 0x409, 1200\nEND\nEND\n' \
        "${2//./,}" "${2//./,}" "$2" > "$work/p.rc"
    x86_64-w64-mingw32-windres "$work/p.rc" "$work/p.o"
    x86_64-w64-mingw32-gcc -Os -s "$work/p.c" "$work/p.o" -o "$1"
}

alone=$work/alone
for name in IDE/CalcIDE.exe IDE/CalcIDE.Loader.exe CalcVBA/calcvba-service.exe CalcVBA/calcvba-cli.exe; do program "$alone/$name" 9.9.9.9; done
program "$alone/IDE/same.dll" 5.0.0.0
echo "of the IDE alone" | tee "$alone/IDE/text.txt" > "$alone/IDE/only-alone.txt"

package=$work/package
calc=$package/DNA-Calc
for name in dna-calc-desktop.exe XLCALL32.DLL DnaCalc.Clock.xll DnaCalc.Uncertain.xll \
    IDE/CalcIDE.exe IDE/CalcIDE.Loader.exe CalcVBA/calcvba-service.exe CalcVBA/calcvba-cli.exe; do program "$calc/$name" 1.0.0.0; done
cp "$alone/IDE/same.dll" "$calc/IDE/same.dll"
echo "of DNA Calc" | tee "$calc/IDE/text.txt" "$calc/README.txt" > "$calc/LICENSE"
mkdir -p "$package/DNA-OneCalc"
cp "$calc"/{dna-calc-desktop.exe,XLCALL32.DLL,README.txt,LICENSE} "$package/DNA-OneCalc/"
program "$package/DNA-OneCalc/dna-onecalc-desktop.exe" 1.0.0.0
# 0.3.1: Windows Installer then takes it for newer than the published 0.3.0.
python3 - "$package" "$(git -C "$root" rev-parse HEAD)" <<'P'
import hashlib, json, pathlib, sys
package = pathlib.Path(sys.argv[1])
def rows(folder):
    at = package / folder
    return [{"name": str(f.relative_to(at)), "bytes": f.stat().st_size, "sha256": hashlib.sha256(f.read_bytes()).hexdigest()}
            for f in sorted(at.rglob("*")) if f.is_file()]
(package / "package-manifest.json").write_text(json.dumps({
    "version": "0.3.1", "commit": sys.argv[2], "target": "x86_64-pc-windows-msvc", "profile": "release",
    "files": rows("DNA-OneCalc"), "calc_files": rows("DNA-Calc")}))
P
(cd "$root" && cargo xtask package installer --package "$package" --out "$work/made")
cp "$work"/made/DNA-Calc-*.msi "$out/dna-calc.msi"
cp "$out/dna-calc.msi" "$out/dna-calc-compares.msi"
msibuild "$out/dna-calc-compares.msi" -q "DELETE FROM \`Property\` WHERE \`Property\`='REINSTALLMODE'"
wixl -a x64 -D "Src=$alone" -o "$out/ide-alone.msi" "$here/ide-alone.wxs"
ls -l "$out"
