#!/bin/bash
# build the xlOil_Python subset as objects
S=/tmp/pxl5/py; O=/tmp/pxl5/build-py; mkdir -p $O
X=/home/ubuntu/projects/DnaCalc/DnaCalc-engine/crates/calc-xll-abi/include; D=/home/ubuntu/work/xlOil-deps; R=/home/ubuntu/work/xlOil
FLAGS="-include /home/ubuntu/work/xlOil-shim/wlibc16.h -include /home/ubuntu/work/xlOil-shim/compat.h -std=c++20 -O0 -fPIC -D_GLIBCXX_EXTERN_TEMPLATE=0 -DXLOIL_NO_SPDLOG -DFMT_HEADER_ONLY=1 -fshort-wchar -fno-strict-aliasing -fpermissive -w -I /home/ubuntu/work/xlOil-shim -I $R/include -I $R/src -I $S -I $R/external/boost-1.67 -I $D/pybind11-xloil/include -I $R/external -I $D/spdlog/include -I $D/tomlplusplus/include -I $X -I $D -I /usr/lib/x86_64-linux-gnu/python3-numpy/numpy/_core/include $(python3-config --includes)"
cd $S
ls *.cpp TypeConversion/*.cpp | grep -v 'PyCOM\|PyRibbon\|PyAppObjects\|PyRtd\|PyStatusBar\|PyAppCallRun\|PyLogWriter.cpp\|PyImage\|PySource' | timeout 1700 xargs -P5 -I{} sh -c "o=$O/\$(echo {} | tr / _).o; [ \$o -nt {} ] || g++ $FLAGS -c {} -o \$o 2> \$o.err || echo FAIL {}"
