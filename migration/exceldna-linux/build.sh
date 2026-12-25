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

# Native side: the ELF host, built against the portable xlcall.h. -fshort-wchar because that header demands a 16-bit XCHAR;
# the host itself uses no wide-character routine. -z nodelete: CoreCLR cannot unload, so neither does the host.
gcc -std=c99 -O2 -fPIC -c "$HERE/older_libc.c" -o "$OUT/older_libc.o"
g++ ${EXTRA:-} -std=c++20 -O2 -fPIC -shared -fshort-wchar -U_FORTIFY_SOURCE -D_FORTIFY_SOURCE=0 -Wall -Wno-unused-function \
  -I "$X" -I "$SRC/Source/ExcelDna.Host.Linux" "$SRC/Source/ExcelDna.Host.Linux/host_linux.cpp" \
  "$SRC/Source/ExcelDna.Host.Linux/exports.S" "$OUT/older_libc.o" -Wl,-z,nodelete -Wl,-z,now -ldl -o "$OUT/ExcelDnaTest.xll"

# The add-in project packs itself (ExcelDna.AddIn.Linux.targets, after Build): packed/ExcelDnaTestAddIn.xll is the one-file add-in.
# The packing step is an MSBuild task (PackExcelAddInLinux, ExcelDna.AddIn.Tasks.Linux), built here as the NuGet package would carry it.
dotnet build "$SRC/Source/ExcelDna.AddIn.Tasks.Linux/ExcelDna.AddIn.Tasks.Linux.csproj" -c Release -o "$OUT/tasks" -v q
mkdir -p "$OUT/packed"; rm -f "$OUT/packed/"*
dotnet build "$HERE/addin/ExcelDnaTestAddIn.csproj" -c Release -p:ExcelDnaIntegration="$OUT/managed/ExcelDna.Integration.dll" \
  -p:EnableWindowsTargeting=true -o "$OUT/addin" -v q \
  -p:ExcelDnaLinuxHost="$OUT/ExcelDnaTest.xll" -p:ExcelDnaLinuxTasks="$OUT/tasks/ExcelDna.AddIn.Tasks.Linux.dll" -p:ExcelDnaLinuxManaged="$OUT/managed" \
  -p:ExcelDnaLinuxDna="$HERE/addin/ExcelDnaTestAddIn.dna" -p:ExcelDnaLinuxTargets="$SRC/Source/ExcelDna.Host.Linux/ExcelDna.AddIn.Linux.targets"

cp "$OUT/addin/packed/"* "$OUT/packed/"

# The NuGet package (Package/ExcelDna.AddIn.Linux) and an add-in that uses only a PackageReference to it.
cp "$OUT/ExcelDnaTest.xll" "$OUT/ExcelDna.Host.Linux.so"
for stale in nupkg nuget-packages package-addin package-addin-src; do [ -d "$OUT/$stale" ] && rm -r "$OUT/$stale"; done
mkdir -p "$OUT/nupkg"
dotnet pack "$SRC/Package/ExcelDna.AddIn.Linux/ExcelDna.AddIn.Linux.csproj" -c Release -p:ExcelDnaLinuxBuild="$OUT" -o "$OUT/nupkg" -v q
cp -r "$HERE/package-addin" "$OUT/package-addin-src"; cp "$HERE/addin/Functions.cs" "$OUT/package-addin-src/"
# Excel's objects and events under their own names (Microsoft.Office.Interop.Excel), for add-ins that use the object model.
OBJECTS=$OUT/objects; [ -d "$OBJECTS" ] && rm -r "$OBJECTS"
(cd "$REPO" && cargo xtask object-library --out "$OBJECTS")
dotnet pack "$OBJECTS/DnaCalc.Excel.csproj" -c Release -p:PackageId=DnaCalc.Excel.AddIn -p:Version=0.1.0-linux -p:Authors="DNA Kode" -p:PackageLicenseExpression=MIT \
  -p:PackageProjectUrl=https://github.com/DnaCalc/DnaCalc -p:PackageDescription="DNA Calc's workbook objects and events under the names of Excel's object library%2C for .NET add-ins without COM." \
  -o "$OUT/nupkg" -v q
dotnet build "$OUT/package-addin-src/PackageAddIn.csproj" -c Release -o "$OUT/package-addin" -v q \
  -p:RestoreSources="$OUT/nupkg%3Bhttps://api.nuget.org/v3/index.json" -p:RestorePackagesPath="$OUT/nuget-packages"
rm -r "$OUT/package-addin-src"
cp "$OUT/managed/ExcelDna.ManagedHost.dll" "$OUT/managed/ExcelDna.Loader.dll" "$OUT/managed/ExcelDna.Integration.dll" "$OUT/"
[ -f "$OUT/managed/ExcelDna.ManagedHost.deps.json" ] || true
cp "$OUT/addin/ExcelDnaTestAddIn.dll" "$OUT/"
cp "$HERE/addin/ExcelDnaTest.dna" "$OUT/"
# The folder that DNA Calc needs to run Windows add-ins as they are (docs/architecture/WINDOWS_COMPATIBILITY.md). In it Excel's
# objects have the add-in's own COM interfaces too.
[ -d "$OUT/objects-com" ] && rm -r "$OUT/objects-com"
mkdir -p "$OUT/objects-com" "$OUT/excel-dna"
cp "$OBJECTS"/*.cs "$OBJECTS"/*.csproj "$OUT/objects-com/"
dotnet build "$OUT/objects-com/DnaCalc.Excel.csproj" -c Release -p:DefineConstants=WINDOWS_COMPATIBILITY -o "$OUT/objects-com/out" -v q
# Stand-ins for the libraries that a Windows add-in may count on Office to have, and what starts a .NET COM add-in.
dotnet build "$OBJECTS/interop/Microsoft.Office.Interop.Excel/Microsoft.Office.Interop.Excel.csproj" -c Release -o "$OUT/objects-com/interop" -v q
dotnet build "$OBJECTS/interop/Extensibility/Extensibility.csproj" -c Release -o "$OUT/objects-com/interop" -v q
rm -rf "$OUT/com-addin"; cp -r "$REPO/crates/calc-addin-host/dotnet" "$OUT/com-addin"
dotnet build "$OUT/com-addin/DnaCalc.ComAddIn.csproj" -c Release -o "$OUT/com-addin/out" -v q \
  -p:ExcelDnaIntegration="$OUT/ExcelDna.Integration.dll" -p:DnaCalcExcel="$OUT/objects-com/out/DnaCalc.Excel.dll"
dotnet build "$OUT/com-addin/forms/System.Windows.Forms.csproj" -c Release -o "$OUT/com-addin/forms/out" -v q
cp "$OUT"/objects-com/interop/{Microsoft.Office.Interop.Excel,office,Microsoft.Vbe.Interop,stdole,Extensibility}.dll "$OUT/com-addin/out/DnaCalc.ComAddIn.dll" "$OUT/com-addin/forms/out/System.Windows.Forms.dll" "$OUT/excel-dna/"
# Microsoft's packages for what .NET Framework had built in, with their license.
cp "$OUT"/com-addin/out/System.{Configuration.ConfigurationManager,Security.Cryptography.ProtectedData,Diagnostics.EventLog}.dll "$HERE/LICENSE-dotnet-packages.txt" "$OUT/excel-dna/"
cp "$OUT/objects-com/out/DnaCalc.Excel.dll" "$OUT/ExcelDna.Host.Linux.so" "$OUT/ExcelDna.ManagedHost.dll" "$OUT/ExcelDna.Loader.dll" \
  "$OUT/ExcelDna.Integration.dll" "$SRC/LICENSE.txt" "$OUT/excel-dna/"
# An add-in as Windows has it, for the tests of that: its projects are built elsewhere, so that nothing stays here.
for embed in true false; do
  at=$OUT/windows-addin/embed-$embed
  mkdir -p "$at"; cp "$HERE"/windows-addin/* "$at/"
  dotnet build "$at/WindowsAddIn.csproj" -c Release -v q -p:Embed=$embed
done
# And a COM add-in, with Excel's types from each place where such an add-in may have them.
for interop in embed beside office; do
  at=$OUT/com-addins/$interop
  mkdir -p "$at"; cp "$HERE"/com-addin/* "$at/"
  dotnet build "$at/ReportComAddIn.csproj" -c Release -v q -p:Interop=$interop -p:Extensibility="$OUT/excel-dna/Extensibility.dll"
done
# And one for today's .NET, with a task pane of our controls.
rm -rf "$OUT/forms"; mkdir -p "$OUT/forms"; cp -r "$REPO/crates/calc-form-pane/dotnet/"{Forms,FormText.cs} "$OUT/forms/"
dotnet build "$OUT/forms/Forms/DnaCalc.Forms.csproj" -c Release -o "$OUT/forms/out" -v q
at=$OUT/com-addins/pane
mkdir -p "$at"; cp "$HERE"/pane-com-addin/* "$at/"
dotnet build "$at/PaneComAddIn.csproj" -c Release -v q -p:Libraries="$OUT/excel-dna" -p:Forms="$OUT/forms/out/DnaCalc.Forms.dll"
echo "built: $OUT"
