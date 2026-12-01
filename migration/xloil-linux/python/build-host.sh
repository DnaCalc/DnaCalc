#!/bin/bash
# builds libxloil_host.so objects: Interface.cpp, linux_dynamic.cpp, linux_host_stubs.cpp
X=/home/ubuntu/projects/DnaCalc/DnaCalc-engine/crates/calc-xll-abi/include; D=/home/ubuntu/work/xlOil-deps; R=/home/ubuntu/work/xlOil; O=/tmp/pxl5/build-host; mkdir -p $O
FLAGS="-include /home/ubuntu/work/xlOil-shim/wlibc16.h -include /home/ubuntu/work/xlOil-shim/compat.h -std=c++20 -O0 -fPIC -D_GLIBCXX_EXTERN_TEMPLATE=0 -DXLOIL_NO_SPDLOG -DFMT_HEADER_ONLY=1 -fshort-wchar -fno-strict-aliasing -fpermissive -w -I /home/ubuntu/work/xlOil-shim -I /tmp/pxl5/hostsrc -I $R/include -I $R/src -I $R/src/xlOil-Dynamic/.. -I $R/src/xlOilHelpers -I $R/src/xlOil-XLL -I $R/external/boost-1.67 -I $R/external -I $D/spdlog/include -I $D/tomlplusplus/include -I $D -I $X -I /tmp/pxl5/py -I /home/ubuntu/work/xlOil-deps/pybind11-xloil/include -I /usr/lib/x86_64-linux-gnu/python3-numpy/numpy/_core/include $(python3-config --includes)"
for s in $R/src/xlOil/Interface.cpp /tmp/pxl5/hostsrc/linux_dynamic.cpp /tmp/pxl5/hostsrc/linux_host_stubs.cpp; do
  [ -f $s ] || continue
  g++ $FLAGS -c $s -o $O/$(basename $s .cpp).o 2> $O/$(basename $s).err || { echo FAIL $s; grep error $O/$(basename $s).err | head -5; }
done
g++ -shared -o $O/libxloil_host.so $O/*.o -L/home/ubuntu/work/xlOil-build -lxloil_core -Wl,-rpath,/home/ubuntu/work/xlOil-build 2>&1 | grep "undefined reference" | sed 's/.*undefined reference to .//; s/.$//' | sort -u | cut -c1-200
