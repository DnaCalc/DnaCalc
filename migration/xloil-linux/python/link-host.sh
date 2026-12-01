#!/bin/bash
# links libxloil_host.so; the symbols no object defines (COM-backed object model) become throwing stubs
cd /tmp/pxl5
g++ -std=c++20 -O0 -fPIC -fshort-wchar -w -c /home/ubuntu/work/xlOil-shim/wlibc16.cpp -o build-host/wlibc16.o
OBJS="build-py/*.o build-host/wlibc16.o build-host/Interface.o build-host/linux_dynamic.o build-host/linux_host_stubs.o"
g++ -shared -o x.so $OBJS -L/home/ubuntu/work/xlOil-build -lxloil_core -lpython3.14 2>&1 | head -3
nm -D --undefined-only x.so | awk '{print $2}' | grep -E "xloil|Excel" | sed 's/@.*//' | sort -u | tee undef_all.txt >/dev/null
nm -D --defined-only /home/ubuntu/work/xlOil-build/libxloil_core.so | awk '{print $3}' | sort -u | tee core_defs.txt >/dev/null
comm -23 undef_all.txt core_defs.txt | tee missing.txt >/dev/null
python3 hostsrc/gen_unavailable.py missing.txt | tee build-host/unavailable.S >/dev/null
g++ -c build-host/unavailable.S -o build-host/unavailable.o
g++ -shared -o build-host/libxloil_host.so $OBJS build-host/unavailable.o -L/home/ubuntu/work/xlOil-build -lxloil_core -lpython3.14 -Wl,--no-undefined -Wl,-rpath,/home/ubuntu/work/xlOil-build 2>&1 | grep "undefined reference" | sed 's/.*undefined reference to .//' | sort -u | head -20
wc -l < missing.txt
