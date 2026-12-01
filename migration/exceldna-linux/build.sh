#!/usr/bin/env bash
# dc-viod1: build Excel-DNA for Linux from the `linux` branch of a clone of github.com/Excel-DNA/ExcelDna
# (EXCELDNA_SRC, default ~/projects/ExcelDna) and a test add-in, into EXCELDNA_OUT.
# Output: ExcelDnaTest.xll (the ELF native host, renamed), ExcelDna.ManagedHost/Loader/Integration.dll,
# ExcelDnaTestAddIn.dll and ExcelDnaTest.dna. Nothing here is pushed to the Excel-DNA repository.
set -euo pipefail
HERE=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
REPO=$(cd "$HERE/../.." && pwd)
SRC=${EXCELDNA_SRC:-$HOME/projects/ExcelDna}
OUT=${EXCELDNA_OUT:-$HOME/work/exceldna-linux-build}
X=$REPO/crates/calc-xll-abi/include
export DOTNET_CLI_TELEMETRY_OPTOUT=1 DOTNET_NOLOGO=1
mkdir -p "$OUT"

# Managed side: the net6.0-windows variant (the Windows .NET build, dynamic registration) compiles on Linux and runs on Microsoft.NETCore.App;
# its Windows-only calls (COM, user32) are reached only by features this build reports as unavailable.
dotnet build "$SRC/Source/ExcelDna.ManagedHost/ExcelDna.ManagedHost.csproj" -f net6.0-windows -c Release \
  -p:EnableWindowsTargeting=true -o "$OUT/managed" -v q
dotnet build "$HERE/addin/ExcelDnaTestAddIn.csproj" -c Release -p:ExcelDnaIntegration="$OUT/managed/ExcelDna.Integration.dll" \
  -p:EnableWindowsTargeting=true -o "$OUT/addin" -v q

# Native side: the ELF host, built against the portable xlcall.h. -fshort-wchar because that header demands a 16-bit XCHAR;
# the host itself uses no wide-character routine. -z nodelete: CoreCLR cannot unload, so neither does the host.
g++ -std=c++20 -O2 -fPIC -shared -fshort-wchar -U_FORTIFY_SOURCE -D_FORTIFY_SOURCE=0 -Wall -Wno-unused-function \
  -I "$X" -I "$SRC/Source/ExcelDna.Host.Linux" "$SRC/Source/ExcelDna.Host.Linux/host_linux.cpp" \
  "$SRC/Source/ExcelDna.Host.Linux/exports.S" -Wl,-z,nodelete -Wl,-z,now -ldl -o "$OUT/ExcelDnaTest.xll"

# Packing: one file. The host with the managed assemblies and the .dna appended (pack_linux.cpp).
g++ -std=c++20 -O2 "$SRC/Source/ExcelDna.Host.Linux/pack_linux.cpp" -o "$OUT/exceldna-pack-linux"
mkdir -p "$OUT/packed"; rm -f "$OUT/packed/"*
"$OUT/exceldna-pack-linux" "$OUT/ExcelDnaTest.xll" "$OUT/packed/ExcelDnaPacked.xll" \
  "$OUT/managed/ExcelDna.ManagedHost.dll" "$OUT/managed/ExcelDna.Loader.dll" "$OUT/managed/ExcelDna.Integration.dll" \
  "$OUT/addin/ExcelDnaTestAddIn.dll" "$HERE/addin/ExcelDnaPacked.dna"

cp "$OUT/managed/ExcelDna.ManagedHost.dll" "$OUT/managed/ExcelDna.Loader.dll" "$OUT/managed/ExcelDna.Integration.dll" "$OUT/"
[ -f "$OUT/managed/ExcelDna.ManagedHost.deps.json" ] || true
cp "$OUT/addin/ExcelDnaTestAddIn.dll" "$OUT/"
cp "$HERE/addin/ExcelDnaTest.dna" "$OUT/"
echo "built: $OUT"
