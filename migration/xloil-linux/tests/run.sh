#!/bin/bash
# xlOil's own unit tests (xlOil/tests/*.cpp), built against the libraries of build-host.sh and run. Left out: Environment (the
# Windows registry), CodePageConversion (Visual C++'s own conversions), TestCOM, TestThunker and TestSimpleAllocator (machine
# code made for each function), which test what is not here.
. "$(dirname "$0")/../env.sh"
at=$OUT/unit-tests; mkdir -p "$at"
failed=0
for name in Date PString TestArrayBuilder TestCache TestExcelCall TestExcelObj TestGuid TestRange TestStringUtils TestTempFile; do
  python3 "$HERE/tests/unit_tests_main.py" "$R/tests/$name.cpp" > "$at/$name.cpp"
  if g++ $COMMON -D_WIN64 -I "$HERE/tests" -o "$at/$name" "$at/$name.cpp" "$OUT/wlibc16.o" "$OUT/wstring_inst.o" -L"$OUT" -lxloil_host -lxloil_core \
    "-Wl,-rpath,$OUT" 2> "$at/$name.err"; then
    "$at/$name" || failed=1
  else
    echo "FAILED $name: it doesn't compile"; grep -m3 "error\|undefined" "$at/$name.err"; failed=1
  fi
done
exit $failed
