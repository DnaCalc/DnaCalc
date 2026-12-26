# dc-vengg: paths and flags shared by the xlOil Linux build scripts (source this file).
# XLOIL_WORK  directory holding the upstream clone and its dependency clones (default ~/work):
#               $XLOIL_WORK/xlOil       upstream at the pin, with xlOil-0.22.1-linux-shim.patch applied
#               $XLOIL_WORK/xlOil-deps  spdlog, tomlplusplus, CTPL, pybind11-xloil (see README.md)
# XLOIL_OUT   build output (default $XLOIL_WORK/xloil-linux-build); XLOIL_LINUX_BUILD for the tests is this directory
# OPT         optimisation level (default -O1); EXTRA extra compiler flags (e.g. -fsanitize=address)
HERE=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
REPO=$(cd "$HERE/../.." && pwd)
W=${XLOIL_WORK:-$HOME/work}
R=$W/xlOil
D=$W/xlOil-deps
OUT=${XLOIL_OUT:-$W/xloil-linux-build}
OPT=${OPT:--O1}
X=$REPO/crates/calc-xll-abi/include
SHIM=$HERE/shim
COM=$REPO/crates/calc-object-model/cpp
INC=$OUT/inc
mkdir -p "$OUT" "$INC"
ln -sfn "$R/include/xloil" "$INC/xlOil"; ln -sfn "$R/include/xloil" "$INC/xloil"
ln -sfn "$R/src/xlOil-XLL" "$INC/xloil-XLL"; ln -sfn "$R/src/xlOilHelpers" "$INC/XlOilHelpers"; ln -sfn "$R/src/xlOilHelpers" "$INC/xloilHelpers"
ln -sfn "$R/src/xlOil-XLL" "$INC/xloil-xll"
# _FORTIFY_SOURCE (Ubuntu's default from -O1) turns wmemcpy into glibc's __wmemcpy_chk, which copies 4-byte
# wchar_t: with -fshort-wchar that overruns every wide string it touches (the -O1 heap corruption).
COMMON="-include $SHIM/wlibc16.h -include $SHIM/compat.h -std=c++20 $OPT -fPIC -U_FORTIFY_SOURCE -D_FORTIFY_SOURCE=0 \
 -D_GLIBCXX_EXTERN_TEMPLATE=0 -DNDEBUG -DXLOIL_NO_SPDLOG -DFMT_HEADER_ONLY=1 -fshort-wchar -fno-strict-aliasing -fpermissive -w $EXTRA \
 -I $INC -I $SHIM -I $R/include -I $R/src -I $R/src/xlOilHelpers -I $R/src/xlOil-XLL -I $R/external/boost-1.67 -I $R/external \
 -I $D/spdlog/include -I $D/tomlplusplus/include -I $D/CTPL -I $D -I $X -I $COM"
# libstdc++ exports its own 32-bit std::wstring members; ours are 16-bit. Keep ours private to each library so
# neither side binds to the other's, and give every library its own copy (wstring_inst.o, wlibc16.o).
WSTR_MAP=$SHIM/wstring-local.map
LINKFLAGS="-shared $EXTRA -Wl,--version-script=$WSTR_MAP"
# the C++ library objects every xlOil shared library carries
wlibc16_obj() {
  [ -f "$OUT/wlibc16.o" ] && [ "$OUT/wlibc16.o" -nt "$SHIM/wlibc16.cpp" ] || g++ -std=c++20 $OPT -fPIC -fshort-wchar -w $EXTRA -c "$SHIM/wlibc16.cpp" -o "$OUT/wlibc16.o"
}
wstring_obj() {
  [ -f "$OUT/wstring_inst.o" ] && [ "$OUT/wstring_inst.o" -nt "$SHIM/wstring_inst.cpp" ] || g++ $COMMON -c "$SHIM/wstring_inst.cpp" -o "$OUT/wstring_inst.o"
}
