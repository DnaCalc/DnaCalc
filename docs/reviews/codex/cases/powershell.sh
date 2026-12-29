#!/usr/bin/env bash
# From the root of the DNA Calc revision under test, on Linux x86-64.
set -eu
cases=$(dirname "$(realpath "$0")")
target=$(realpath -m "${CARGO_TARGET_DIR:-target}")
out=$target/table-review
src=crates/calc-hosting-ffi
native=$out/DnaCalc/lib/runtimes/linux-x64/native
mkdir -p "$native"
cargo build --locked -p calc-hosting-ffi --target-dir "$target"
dotnet build "$src/dotnet/DnaCalc.Excel/DnaCalc.Excel.csproj" -c Release -p:Version=0.3.1 \
    --artifacts-path "$out/built" --disable-build-servers -m:1 -v:q
cp "$src"/powershell/DnaCalc/DnaCalc.ps{d,m}1 "$out/DnaCalc/"
cp "$out"/built/bin/DnaCalc.Excel/release/DnaCalc{,.Excel}.dll "$out/DnaCalc/lib/"
cp "$target/debug/libdnacalc.so" "$native/libdnacalc_native.so"
pwsh -NoProfile -NonInteractive -File "$cases/$1.ps1" -Module "$out/DnaCalc" -Folder "$out"
