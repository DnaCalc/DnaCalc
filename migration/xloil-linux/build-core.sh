#!/bin/sh
# dc-vengg: build the xlOil XLL core as an ELF .so against our xlcall.c.
X=/home/ubuntu/projects/DnaCalc/DnaCalc-engine/crates/calc-xll-abi/include; D=/home/ubuntu/work/xlOil-deps; R=/home/ubuntu/work/xlOil; O=/home/ubuntu/work/xlOil-build
mkdir -p $O
FLAGS="-include /home/ubuntu/work/xlOil-shim/wlibc16.h -include /home/ubuntu/work/xlOil-shim/compat.h -U SPDLOG_WCHAR_TO_UTF8_SUPPORT -std=c++20 -O0 -fPIC -D_GLIBCXX_EXTERN_TEMPLATE=0 -DXLOIL_NO_SPDLOG -DFMT_HEADER_ONLY=1 -fshort-wchar -fno-strict-aliasing -fpermissive -w -I /home/ubuntu/work/xlOil-shim -I $R/include -I $R/src -I $R/src/xlOilHelpers -I $R/src/xlOil-XLL -I $R/external/boost-1.67 -I $R/external -I $D/spdlog/include -I $D/tomlplusplus/include -I $D/CTPL -I $X"
SRCS="$(ls $R/src/xlOil-XLL/*.cpp | grep -v 'Log\|XlCall') $R/src/xlOilHelpers/Environment.cpp $R/src/xlOilHelpers/GuidUtils_linux.cpp /home/ubuntu/work/xlOil-shim/wstring_inst.cpp /home/ubuntu/work/xlOil-shim/wlibc16.cpp /home/ubuntu/work/xlOil-shim/linux_events.cpp"
fail=0
for s in $SRCS; do
  o=$O/$(basename $s .cpp).o
  if [ ! -f $o ] || [ $s -nt $o ] || [ -n "$FORCE" ]; then if [ "$(basename $s)" = wlibc16.cpp ]; then F="-std=c++20 -O0 -fPIC -fshort-wchar -w"; else F="$FLAGS"; fi; g++ $F -c $s -o $o 2> $O/$(basename $s).err || { echo "FAIL $s"; fail=1; }; fi
done
gcc -O0 -fPIC -fshort-wchar -w -I $X -c $X/xlcall.c -o $O/xlcall.o || fail=1
if [ $fail = 0 ]; then g++ -shared -o $O/libxloil_core.so $O/*.o 2> $O/link.err; echo "link rc=$?"; head -c 4000 $O/link.err; fi
# the UDF fixture, linked to the core
if [ $fail = 0 ]; then g++ $FLAGS -shared -o $O/xloil_udf_test.so /home/ubuntu/work/xlOil-shim/xloil_udf_test.cpp -L$O -lxloil_core -Wl,-rpath,$O 2> $O/udf.err; echo "udf rc=$?"; head -c 3000 $O/udf.err; fi
