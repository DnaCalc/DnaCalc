#!/bin/bash
X=/home/ubuntu/projects/DnaCalc/DnaCalc-engine/crates/calc-xll-abi/include; D=/home/ubuntu/work/xlOil-deps; R=/home/ubuntu/work/xlOil; O=/tmp/pxl5/build-host
g++ -include /home/ubuntu/work/xlOil-shim/wlibc16.h -include /home/ubuntu/work/xlOil-shim/compat.h -std=c++20 -O0 -fPIC -D_GLIBCXX_EXTERN_TEMPLATE=0 -DXLOIL_NO_SPDLOG -DFMT_HEADER_ONLY=1 -fshort-wchar -fpermissive -w -I /home/ubuntu/work/xlOil-shim -I $R/include -I $R/src -I $R/external -I $R/external/boost-1.67 -I $D/tomlplusplus/include -I $D/spdlog/include -I $D -I $X -shared -o $O/xloil_py_test.xll /tmp/pxl5/drv/xloil_py_test.cpp -L$O -lxloil_host -L/home/ubuntu/work/xlOil-build -lxloil_core -Wl,-rpath,$O -Wl,-rpath,/home/ubuntu/work/xlOil-build -Wl,--no-undefined 2>&1 | head -20
cp /tmp/pxl5/drv/xloil_py_test.py $O/
