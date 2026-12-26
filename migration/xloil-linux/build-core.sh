#!/bin/bash
# dc-vengg: build the xlOil XLL core as an ELF .so against our xlcall.c, and the UDF fixture on top of it.
# usage: [XLOIL_WORK=..] [XLOIL_OUT=..] [OPT=-O1] [FORCE=1] build-core.sh
. "$(dirname "$0")/env.sh"
O=$OUT/core; mkdir -p $O
SRCS="$(ls $R/src/xlOil-XLL/*.cpp | grep -v 'Log\|XlCall') $R/src/xlOilHelpers/Environment.cpp $R/src/xlOilHelpers/GuidUtils_linux.cpp $SHIM/linux_events.cpp $SHIM/linux_log.cpp $COM/excel_com.cpp"
fail=0
for s in $SRCS; do
  o=$O/$(basename $s .cpp).o
  if [ ! -f $o ] || [ $s -nt $o ] || [ -n "$FORCE" ]; then g++ $COMMON -c $s -o $o 2> $O/$(basename $s).err || { echo "FAIL $s"; fail=1; }; fi
done
gcc $OPT -fPIC -fshort-wchar -U_FORTIFY_SOURCE -D_FORTIFY_SOURCE=0 -w $EXTRA -I $X -c $X/xlcall.c -o $O/xlcall.o || fail=1
[ $fail = 0 ] || exit 1
wlibc16_obj; wstring_obj
g++ $LINKFLAGS -o $OUT/libxloil_core.so $O/*.o $OUT/wlibc16.o $OUT/wstring_inst.o 2> $O/link.err; echo "core link rc=$?"; head -c 4000 $O/link.err
g++ $COMMON $LINKFLAGS -o $OUT/xloil_udf_test.so $SHIM/xloil_udf_test.cpp $OUT/wlibc16.o $OUT/wstring_inst.o \
  -L$OUT -lxloil_core '-Wl,-rpath,$ORIGIN' 2> $O/udf.err; echo "udf rc=$?"; head -c 3000 $O/udf.err
