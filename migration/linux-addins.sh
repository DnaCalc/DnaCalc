#!/usr/bin/env bash
# Builds and tests the add-in libraries that DNA Calc runs on Linux, with their samples, from their public sources:
# Excel-DNA (its `linux` branch) and xlOil with Python. `cargo xtask nightly` runs it each night.
#
#   migration/linux-addins.sh build [exceldna|xloil]   fetch, patch and build into $LINUX_ADDINS
#   migration/linux-addins.sh test  [exceldna|xloil]   run the tests that a plain `cargo test` leaves out
#
# LINUX_ADDINS (default ~/work/linux-addins) keeps the sources, the builds and env.sh, which has the variables that the
# tests read, and packages/, what an add-in author needs. PYTHONS (default python3) are the Pythons to build xlOil for, separated by
# spaces: each needs its headers and numpy, and the tests use the last one. It needs git, g++, cargo and, for xlOil, Python with its headers and numpy. .NET is fetched when it is not there.
set -euo pipefail
HERE=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
REPO=$(cd "$HERE/.." && pwd)
WORK=${LINUX_ADDINS:-$HOME/work/linux-addins}
DOTNET_CHANNEL=10.0
PYTHONS=${PYTHONS:-python3}
EXCELDNA=93f122892e5c727bd3720e67af7475b965fb33b3
SAMPLES=ba5732c7d67d65fbc8610f714371f178aa0e5a8d
export DOTNET_CLI_TELEMETRY_OPTOUT=1 DOTNET_NOLOGO=1 CARGO_INCREMENTAL=0
mkdir -p "$WORK"

# The built files name their sources from here on, and not by this computer's folders. MSBuild reads PathMap.
export PathMap="$WORK=/linux-addins,$REPO=/DnaCalc" EXTRA="-ffile-prefix-map=$WORK=/linux-addins -ffile-prefix-map=$REPO=/DnaCalc"
# With g++ 11 the libraries need glibc 2.34 and, for xlOil, GLIBCXX_3.4.30: Ubuntu 22.04, Debian 12, Fedora 36 or later. A newer g++ needs newer systems.
if command -v g++-11 >/dev/null; then
  mkdir -p "$WORK/compiler"
  ln -sf "$(command -v g++-11)" "$WORK/compiler/g++"
  export PATH=$WORK/compiler:$PATH
fi

# fetch <folder> <address> <commit>: a clone with exactly that commit and nothing else in it.
fetch() {
  local to=$WORK/$1
  if [ "$(git -C "$to" rev-parse HEAD 2>/dev/null)" != "$3" ]; then
    git init -q "$to"
    git -C "$to" fetch -q --depth 1 "$2" "$3"
    git -C "$to" checkout -q --force FETCH_HEAD
  fi
  git -C "$to" reset -q --hard
}

# fetch_sqlite: SQLite's one source file, for xlOil's SQL functions. SQLite gives the SHA3-256 of each file on its download page.
fetch_sqlite() {
  local to=$WORK/xlOil-deps/sqlite name=sqlite-amalgamation-3550000
  local sum=d1ae05ff834bde94ce8d795034d3727ea12fae09711b96703539ba580b824214
  if [ "$(cat "$to/sha3" 2>/dev/null)" = $sum ]; then return; fi
  rm -rf "$to"
  mkdir -p "$to"
  curl -fsSL "https://www.sqlite.org/2026/$name.zip" -o "$to/$name.zip"
  python3 -I - "$to/$name.zip" $sum "$to" <<'END'
import hashlib, os, sys, zipfile
path, expected, to = sys.argv[1:]
with open(path, "rb") as file:
    found = hashlib.sha3_256(file.read()).hexdigest()
if found != expected:
    sys.exit(f"{path} is not the SQLite that was looked at: {found}")
with zipfile.ZipFile(path) as archive:
    for name in ("sqlite3.c", "sqlite3.h", "sqlite3ext.h"):
        with open(os.path.join(to, name), "wb") as out:
            out.write(archive.read(f"{os.path.basename(path)[:-4]}/{name}"))
with open(os.path.join(to, "sha3"), "w") as out:
    out.write(expected)
END
}

dotnet_here() {
  if dotnet --list-sdks 2>/dev/null | grep -q "^10\."; then return; fi
  if [ ! -x "$WORK/dotnet/dotnet" ]; then
    curl -fsSL https://dot.net/v1/dotnet-install.sh -o "$WORK/dotnet-install.sh"
    bash "$WORK/dotnet-install.sh" --channel $DOTNET_CHANNEL --install-dir "$WORK/dotnet"
  fi
  export DOTNET_ROOT=$WORK/dotnet PATH=$WORK/dotnet:$PATH
}

build_exceldna() {
  dotnet_here
  fetch ExcelDna https://github.com/Excel-DNA/ExcelDna.git $EXCELDNA
  # What the branch `linux` doesn't have yet. The files it adds are there from the last build.
  git -C "$WORK/ExcelDna" clean -qfd
  git -C "$WORK/ExcelDna" apply "$HERE/exceldna-linux/after-93f1228.patch"
  fetch samples https://github.com/Excel-DNA/samples.git $SAMPLES
  export EXCELDNA_SRC=$WORK/ExcelDna EXCELDNA_SAMPLES=$WORK/samples EXCELDNA_OUT=$WORK/exceldna-build
  "$HERE/exceldna-linux/build.sh"
  python3 "$HERE/exceldna-linux/samples.py"
}

build_xloil() {
  local python
  for python in $PYTHONS; do
    "$python" -c 'import numpy, sysconfig, os; assert os.path.exists(sysconfig.get_path("include") + "/Python.h")' 2>/dev/null ||
      { echo "xlOil needs numpy and Python's headers (python3-dev) for $python" >&2; exit 1; }
  done
  local x=$HERE/xloil-linux
  fetch xlOil https://github.com/cunnane/xlOil.git 920c71f5e33e8b8ab715dc1d72d1216b16e6eacc
  fetch xlOil-deps/spdlog https://github.com/gabime/spdlog.git 100f30043f33277122e0991c83845a2617172ffd
  fetch xlOil-deps/tomlplusplus https://github.com/marzer/tomlplusplus.git 30172438cee64926dc41fdd9c11fb3ba5b2ba9de
  fetch xlOil-deps/CTPL https://github.com/vit-vit/CTPL.git 437e135dbd94eb65b45533d9ce8ee28b5bd37b6d
  fetch xlOil-deps/pybind11-xloil https://github.com/cunnane/pybind11.git 1f857db1ce7d2af8d8fce410db1d007b00b72cc0
  fetch_sqlite
  git -C "$WORK/xlOil" clean -qfd
  git -C "$WORK/xlOil" apply "$x/xlOil-0.22.1-linux-shim.patch"
  git -C "$WORK/xlOil-deps/pybind11-xloil" apply "$x/python/pybind11-xloil-linux.patch"
  export XLOIL_WORK=$WORK XLOIL_OUT=$WORK/xloil-build JOBS=${JOBS:-$(nproc)}
  rm -rf "$WORK/python-packages"
  mkdir -p "$WORK/python-packages"
  for python in $PYTHONS; do
    # Objects older than a patch or a header would stay, so each build starts anew.
    rm -rf "$WORK/xloil-build"
    (
      PATH=$(dirname "$(command -v "$python")"):$PATH
      bash "$x/build-core.sh"
      bash "$x/build-host.sh"
      bash "$x/python/build-python.sh"
      test -f "$XLOIL_OUT/xloil_plugin_test.xll"
      mkdir "$XLOIL_OUT/kit/lib/licences"
      python3 "$HERE/linux-licences.py" xloil "$WORK" > "$XLOIL_OUT/kit/lib/licences/LICENCES.txt"
      tar -czf "$WORK/python-packages/xloil-python-$(python3 -c 'import sys; print("%d.%d" % sys.version_info[:2])')-linux-$(uname -m).tar.gz" \
        --owner=0 --group=0 --exclude=__pycache__ --transform 's/^kit/xloil/' -C "$XLOIL_OUT" kit
      # The C++ part is the same for every Python.
      mkdir "$XLOIL_OUT/kit-cpp/licences"
      cp "$XLOIL_OUT/kit/lib/licences/LICENCES.txt" "$XLOIL_OUT/kit-cpp/licences/"
      tar -czf "$WORK/python-packages/xloil-cpp-linux-$(uname -m).tar.gz" --owner=0 --group=0 --transform 's/^kit-cpp/xloil-cpp/' -C "$XLOIL_OUT" kit-cpp
    )
  done
}

write_env() {
  cat > "$WORK/env.sh" <<END
export EXCELDNA_LINUX_BUILD=$WORK/exceldna-build XLOIL_LINUX_BUILD=$WORK/xloil-build
export XLOIL_PYTHON_PACKAGE=$WORK/xlOil/libs/xlOil_Python/Package PYTHONEXECUTABLE=$("${PYTHONS##* }" -c 'import sys; print(sys.executable)')
END
  if [ -x "$WORK/dotnet/dotnet" ]; then echo "export DOTNET_ROOT=$WORK/dotnet PATH=$WORK/dotnet:\$PATH" >> "$WORK/env.sh"; fi
}

# What an add-in author needs: the two NuGet packages, xlOil's folders for this Python and for C++, and our samples ready to load.
pack() {
  local to=$WORK/packages
  rm -rf "$to"
  mkdir -p "$to/samples"
  # For Windows compatibility: DNA Calc finds it beside the program, or by DNACALC_EXCEL_DNA.
  cp -r "$WORK/exceldna-build/excel-dna" "$to/"
  cp "$WORK"/exceldna-build/nupkg/*.nupkg "$to/"
  cp "$WORK"/python-packages/*.tar.gz "$to/"
  # Excel's objects for a C++ add-in without xlOil.
  local cpp=$WORK/excel-cpp
  rm -rf "$cpp"
  (cd "$REPO" && cargo xtask object-library --cpp "$cpp")
  cp "$REPO"/crates/calc-xll-abi/include/xlcall.{h,c} "$REPO/docs/guide/linux/addins/cpp/objects.cpp" "$REPO/LICENSE" "$cpp/"
  tar -czf "$to/excel-cpp.tar.gz" --owner=0 --group=0 -C "$WORK" excel-cpp
  python3 "$HERE/linux-licences.py" samples "$WORK" > "$to/samples/LICENCES.txt"
  awk -F'\t' '$2 == "built" { print $3 }' "$WORK/exceldna-build/samples/build.tsv" | while read -r xll; do
    # RtdPerformance registers no function: there is nothing to try in it.
    case "$(basename "$xll")" in RtdPerformance-*) ;; *) cp "$xll" "$to/samples/" ;; esac
  done
}

# Each of these starts .NET or Python in its own process, and both live until the process ends: one test file at a time.
run() { tests "$@" -- --ignored --test-threads=1; }

# A failure doesn't keep the other tests from running.
failed=0
tests() { cargo test "$@" || failed=1; }

test_exceldna() {
  run -p calc-xll-host --test exceldna_linux --test exceldna_linux_options
  run -p calc-addin-host --test exceldna_linux --test exceldna_linux_rtd
  tests -p calc-addin-host --test exceldna_linux_samples -- --ignored --exact samples --nocapture
  tests -p dnacalc -- --ignored --test-threads=1 --skip xloil excel_dna
  tests -p dna-calc-desktop -- --ignored --test-threads=1 --skip xloil excel_dna
}

test_xloil() {
  XLOIL_WORK=$WORK XLOIL_OUT=$WORK/xloil-build bash "$HERE/xloil-linux/tests/run.sh" || failed=1
  run -p calc-xll-host --test xloil_linux
  tests -p dnacalc --test cli -- --ignored python_file xloils_
  tests -p dna-calc-desktop --bin dna-calc-desktop -- --ignored a_cpp_add_in
  # Python starts once in a process.
  for name in follows_the_sheet_and_writes_it has_its_ribbon stops_a_save hears_a_right_click; do
    tests -p dna-calc-desktop --bin dna-calc-desktop -- --ignored --exact addins::tests::a_python_add_in_$name
  done
  run -p calc-addin-host --test xloil_plugins_linux --test xloil_python_linux --test xloil_python_ini_linux --test xloil_ini_search_linux
}

# One workbook with functions of both.
test_both() { tests -p dnacalc --test cli -- --ignored excel_dna_and_xloil; }

# The first add-ins of docs/architecture/LINUX_ADDINS.md, built and run as it says.
test_guide() {
  local at=$WORK/guide first=$REPO/docs/guide/linux/addins abi=$REPO/crates/calc-xll-abi/include
  rm -rf "$at"
  mkdir -p "$at/python"
  cp -r "$first/csharp" "$at/"
  cc -Wall -Werror -shared -fPIC -fshort-wchar -I"$abi" -o "$at/first.xll" "$first/c/first.c" "$abi/xlcall.c"
  # Excel's objects in C++, which clang writes as Visual C++ does.
  if command -v clang++ > /dev/null; then
    tar -xzf "$WORK/packages/excel-cpp.tar.gz" -C "$at"
    (cd "$at/excel-cpp" && cc -Wall -Werror -fPIC -fshort-wchar -c xlcall.c &&
      clang++ -std=c++17 -Wall -Werror -shared -fPIC -fshort-wchar -fdeclspec -o ../objects.xll objects.cpp excel_com.cpp xlcall.o)
  fi
  (cd "$at/csharp" && dotnet build -c Release -v q -nologo -p:RestoreSources="$WORK/packages;https://api.nuget.org/v3/index.json" \
    -p:RestorePackagesPath="$WORK/exceldna-build/nuget-packages")
  tar -xzf "$WORK/packages/xloil-python-$("$PYTHONEXECUTABLE" -c 'import sys; print("%d.%d" % sys.version_info[:2])')-linux-$(uname -m).tar.gz" -C "$at/python" --strip-components=1
  cp "$first/python/Prices.py" "$at/python/"
  cp "$at/python/xlOil.xll" "$at/python/Prices.xll"
  LINUX_ADDINS_GUIDE=$at tests -p dnacalc --test cli -- --ignored the_first_addins_of_the_linux_guide
}

what=${2:-all}
case "${1:-}-$what" in build-all | build-exceldna | build-xloil | test-all | test-exceldna | test-xloil) ;; *) sed -n '2,12p' "$0"; exit 2 ;; esac
if [ "$1" = test ]; then . "$WORK/env.sh"; cd "$REPO"; fi
for part in exceldna xloil; do
  if [ "$what" = all ] || [ "$what" = $part ]; then "$1_$part"; fi
done
if [ "$1" = build ]; then
  write_env
  # Both are there, also when only one was built now.
  if [ -d "$WORK/exceldna-build/nupkg" ] && [ -d "$WORK/xloil-build/kit" ]; then pack; fi
elif [ "$what" = all ]; then
  test_both
  test_guide
fi
exit $failed
