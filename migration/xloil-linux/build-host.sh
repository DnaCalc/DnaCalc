#!/bin/bash
# xlOil for add-ins in C++: libxloil_host.so (what xlOil-COM and xlOil-Dynamic do on Windows), xlOil's plugins and its own
# functions, and its C++ sample. Needs build-core.sh run first, with the same XLOIL_WORK, XLOIL_OUT and OPT.
. "$(dirname "$0")/env.sh"
HO=$OUT/host-obj; GEN=$OUT/hostgen; mkdir -p "$HO" "$GEN"
SQLITE=$D/sqlite
python3 "$HERE/host/gen_stubs.py" > "$GEN/linux_dynamic_stubs.inc"
wlibc16_obj; wstring_obj
# compile <folder for objects> <flags> <source>...: those that changed, several at a time. Prints what failed.
compile() {
  local to=$1 flags=$2; shift 2
  mkdir -p "$to"
  local s o
  for s in "$@"; do
    o=$to/$(basename "$s" .cpp).o
    if [ ! -f "$o" ] || [ "$s" -nt "$o" ] || [ -n "$FORCE" ]; then
      echo "g++ $flags $COMMON -c $s -o $o 2> $o.err || { echo FAIL $s; grep -m3 error: $o.err; false; }"
    fi
  done | xargs -P"${JOBS:-5}" -I{} sh -c '{}'
}
# library <file> <libraries> <objects>...
library() {
  local to=$1 libs=$2; shift 2
  g++ $LINKFLAGS -o "$to" "$@" "$OUT/wlibc16.o" "$OUT/wstring_inst.o" -L"$OUT" $libs -Wl,--no-undefined '-Wl,-rpath,$ORIGIN' > "$to.err" 2>&1 ||
    { grep -h "undefined reference\|error" "$to.err" | sort -u | head -20 | c++filt; return 1; }
  rm -f "$to.err"
}
set -e
# Excel's classes as Visual C++ makes them of the type library: for xlOil's own calls, and for an add-in's thisApp().com().
(cd "$REPO" && cargo xtask object-library --cpp "$OUT/com.new" > /dev/null)
mkdir -p "$OUT/com/first"
ln -sfn "$SHIM/xloil" "$OUT/com/first/xlOil"; ln -sfn "$SHIM/xloil" "$OUT/com/first/xloil"  # our ExcelTypeLib.h before xlOil's
for file in "$OUT"/com.new/*; do cmp -s "$file" "$OUT/com/$(basename "$file")" || cp "$file" "$OUT/com/"; done
compile "$HO" "-I $GEN -I $R/src/xlOil-COM" "$R/src/xlOil/Interface.cpp" \
  "$HERE"/host/linux_{dynamic,host_stubs,local_functions,plugins,rtd,app,thread,ribbon,files}.cpp \
  "$R/src/xlOil-COM/RtdAsyncManager.cpp" "$R/src/xlOil-COM/API/RtdServer.cpp"
# These call Excel's classes, as on Windows.
compile "$HO" "-I $OUT/com/first -I $OUT/com -I $R/src/xlOil-COM" \
  "$R"/src/xlOil-COM/{ComVariant,WorkbookScopeFunctions}.cpp "$R/src/xlOil-Dynamic/LocalFunctions.cpp"
library "$OUT/libxloil_host.so" -lxloil_core "$HO"/{Interface,linux_*,RtdAsyncManager,RtdServer,ComVariant,WorkbookScopeFunctions,LocalFunctions}.o
# What a workbook's VBA calls as "xloil.dll" (host/linux_local_functions.cpp).
gcc -shared -o "$OUT/libxloil.so" -Wl,--no-as-needed -L"$OUT" -lxloil_host '-Wl,-rpath,$ORIGIN'
# The plugins, by the names that settings files give them.
compile "$OUT/functions-obj" "" "$HERE/host/functions.cpp" "$R"/src/xlOil-Funcs/{ExcelObjCache,xloHelp,xloLog,xloVersion}.cpp
compile "$OUT/utils-obj" "" "$R"/libs/xlOil_Utils/*.cpp
compile "$OUT/sql-obj" "-DSQLITE_CORE" "$R"/libs/xlOil_SQL/*.cpp
[ -f "$OUT/sql-obj/sqlite3.o" ] || gcc -O2 -fPIC -w $EXTRA -DSQLITE_OMIT_LOAD_EXTENSION -fvisibility=hidden -c "$SQLITE/sqlite3.c" -o "$OUT/sql-obj/sqlite3.o"
library "$OUT/xlOil_Functions.so" "-lxloil_host -lxloil_core" "$OUT"/functions-obj/*.o
library "$OUT/xlOil_Utils.so" "-lxloil_host -lxloil_core" "$OUT"/utils-obj/*.o
library "$OUT/xlOil_SQL.so" "-lxloil_host -lxloil_core" "$OUT"/sql-obj/*.o
# xlOil's sample in C++, and the .xll that loads the plugins.
compile "$OUT/testaddin-obj" "" "$R"/tests/TestAddin/*.cpp
library "$OUT/TestAddin.xll" "-lxloil_host -lxloil_core" "$OUT"/testaddin-obj/*.o
compile "$OUT/driver-obj" "" "$HERE/python/driver/xloil_addin.cpp"
library "$OUT/xlOil.xll" "-lxloil_host -lxloil_core" "$OUT"/driver-obj/xloil_addin.o
echo "xlOil for C++: built"
# The folder to give to someone who writes add-ins in C++.
KIT=$OUT/kit-cpp; rm -rf "${KIT:?}"; mkdir -p "$KIT/lib" "$KIT/include/linux"
cp "$HERE/cpp/xloil-c++" "$HERE/cpp/FirstAddin.cpp" "$KIT/"
cp -r "$R/include/xloil" "$KIT/include/"; ln -s xloil "$KIT/include/xlOil"
python3 "$HERE/../linux-licences.py" mark "$HERE/xlOil-0.22.1-linux-shim.patch" include/xloil "$KIT/include/xloil"
cp -r "$SHIM/xloil/." "$KIT/include/xloil/"
cp "$OUT"/com/*.h "$KIT/include/linux/"
cp "$SHIM"/{Windows.h,combaseapi.h,compat.h,corecrt.h,guiddef.h,oleauto.h,regex,win32_linux.h,wlibc16.h} "$X/xlcall.h" "$KIT/include/linux/"
mkdir -p "$KIT/include/spdlog/fmt" "$KIT/include/boost"
cp -r "$D/spdlog/include/spdlog/fmt/bundled" "$KIT/include/spdlog/fmt/"
cp -r "$R/external/boost-1.67/boost/preprocessor" "$KIT/include/boost/"
ld -r -o "$KIT/lib/char16.o" "$OUT/wlibc16.o" "$OUT/wstring_inst.o"
cp "$WSTR_MAP" "$KIT/lib/char16.map"
for lib in libxloil libxloil_core libxloil_host xlOil_Functions xlOil_Utils xlOil_SQL; do strip --strip-unneeded -o "$KIT/lib/$lib.so" "$OUT/$lib.so"; done
g++ $LINKFLAGS -s -o "$KIT/xlOil.xll" "$OUT/driver-obj/xloil_addin.o" "$OUT/wlibc16.o" "$OUT/wstring_inst.o" -L"$OUT" -lxloil_host -lxloil_core '-Wl,-rpath,$ORIGIN/lib' -Wl,--no-undefined
