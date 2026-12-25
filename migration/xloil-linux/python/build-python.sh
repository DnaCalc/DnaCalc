#!/bin/bash
# dc-vengg: build xlOil_Python for Linux: libxloil_host.so (xlOil_Python + the Linux host layer) and the test XLL.
# Needs build-core.sh run first (same XLOIL_WORK / XLOIL_OUT / OPT). Output goes to $XLOIL_OUT, which is the
# directory the Rust tests take as XLOIL_LINUX_BUILD.
. "$(dirname "$0")/../env.sh"
PY=$OUT/py; PO=$OUT/py-obj; HO=$OUT/host-obj; GEN=$OUT/hostgen; mkdir -p $PO $HO $GEN
[ -f $PY/Main.cpp ] || "$HERE/python/prepare-python-sources.sh" "$R/libs/xlOil_Python" "$PY"
NUMPY=$(python3 -c 'import numpy; print(numpy.get_include())')
PYFLAGS="-I $PY -I $D/pybind11-xloil/include -I $NUMPY -I $(python3 -c 'import sysconfig; print(sysconfig.get_path("include"))')"
# Any CPython that has its shared library: `python3` on PATH decides, or PYLIB.
PYVER=$(python3 -c 'import sys; print("%d.%d" % sys.version_info[:2])')
PYLIB=${PYLIB:--L$(python3 -c 'import sysconfig; print(sysconfig.get_config_var("LIBDIR"))') -lpython$PYVER}
PYSO="-DXLOIL_LIBPYTHON=\"libpython$PYVER.so.1.0\""
fail=0
# 1. the xlOil_Python objects (COM, image and workbook-linked sources stay out; the ribbon is step 2's)
cd $PY
for s in $(ls *.cpp TypeConversion/*.cpp | grep -v 'PyCOM\|PyRibbon\|PyLogWriter.cpp\|PyImage\|PySource'); do
  o=$PO/$(echo $s | tr / _).o
  if [ ! -f $o ] || [ $s -nt $o ] || [ -n "$FORCE" ]; then echo "g++ $COMMON $PYFLAGS -c $s -o $o 2> $o.err || echo FAIL $s"; fi
done | xargs -P${JOBS:-5} -I{} sh -c '{}' ; for e in $PO/*.err; do [ -s $e ] && grep -l "error" $e; done
cp $HERE/python/host/_host_ribbon.py $R/libs/xlOil_Python/Package/xloil/
# 2. the host layer: Interface.cpp (plugin interface), the trampoline pool, the refusals for the COM object model
python3 $HERE/python/host/gen_stubs.py > $GEN/linux_dynamic_stubs.inc
for s in $R/src/xlOil/Interface.cpp $HERE/python/host/linux_dynamic.cpp $HERE/python/host/linux_host_stubs.cpp $HERE/python/host/linux_plugins.cpp $HERE/python/host/linux_rtd.cpp $HERE/python/host/linux_app.cpp $HERE/python/host/linux_thread.cpp $HERE/python/host/linux_ribbon.cpp $HERE/python/host/linux_files.cpp \
    $R/src/xlOil-COM/RtdAsyncManager.cpp $R/src/xlOil-COM/API/RtdServer.cpp; do
  o=$HO/$(basename $s .cpp).o
  if [ ! -f $o ] || [ $s -nt $o ] || [ -n "$FORCE" ]; then g++ $COMMON $PYFLAGS -I $GEN -I $HERE/python/host -I $R/src/xlOil-Dynamic/.. -I $R/src/xlOil-COM -c $s -o $o 2> $o.err || { echo FAIL $s; fail=1; }; fi
done
[ $fail = 0 ] || exit 1
# 3. link: the symbols no object defines (the COM-backed object model) become throwing stubs
wlibc16_obj; wstring_obj
OBJS="$PO/*.o $HO/*.o $OUT/wlibc16.o $OUT/wstring_inst.o"
g++ -shared -o $OUT/x.so $OBJS -L$OUT -lxloil_core $PYLIB 2>&1 | head -3
nm -D --undefined-only $OUT/x.so | awk '{print $2}' | grep -E "xloil|Excel" | sed 's/@.*//' | sort -u > $GEN/undef_all.txt
nm -D --defined-only $OUT/libxloil_core.so | awk '{print $3}' | sort -u > $GEN/core_defs.txt
comm -23 $GEN/undef_all.txt $GEN/core_defs.txt > $GEN/missing.txt
python3 $HERE/python/host/gen_unavailable.py $GEN/missing.txt > $GEN/unavailable.S
g++ -c $GEN/unavailable.S -o $HO/unavailable.o.tmp && mv $HO/unavailable.o.tmp $GEN/unavailable.o
g++ $LINKFLAGS -o $OUT/libxloil_host.so $OBJS $GEN/unavailable.o -L$OUT -lxloil_core $PYLIB -Wl,--no-undefined '-Wl,-rpath,$ORIGIN' 2>&1 \
  | grep "undefined reference" | sed 's/.*undefined reference to .//' | sort -u | head -20
rm -f $OUT/x.so; echo "stubbed symbols: $(wc -l < $GEN/missing.txt)"
# 4. the test XLL (xlAutoOpen starts xlOil_Python) and the Python module it imports
g++ $COMMON "$PYSO" $LINKFLAGS -o $OUT/xloil_py_test.xll $HERE/python/driver/xloil_py_test.cpp $OUT/wlibc16.o $OUT/wstring_inst.o \
  -L$OUT -lxloil_host -lxloil_core -Wl,-rpath,$OUT -Wl,--no-undefined 2>&1 | head -20
cp $HERE/python/driver/xloil_py_test.py $OUT/
# the plugin xlOil_Python is this library (it carries the host layer too): the plugin loader looks for lib<name>.so
ln -sf libxloil_host.so $OUT/libxloil_python.so
# the XLL that loads it from its settings file (dc-vengg)
g++ $COMMON $LINKFLAGS -o $OUT/xloil_plugin_test.xll $HERE/python/driver/xloil_plugin_test.cpp $OUT/wlibc16.o $OUT/wstring_inst.o \
  -L$OUT -lxloil_host -lxloil_core -Wl,-rpath,$OUT -Wl,--no-undefined 2>&1 | head -20
# the folder to give to someone who writes add-ins in Python: xlOil.xll, to be copied and renamed, and lib with xlOil
KIT=$OUT/kit; rm -rf $KIT; mkdir -p $KIT/lib/python
g++ $COMMON $LINKFLAGS -s -o $KIT/xlOil.xll $HERE/python/driver/xloil_addin.cpp $OUT/wlibc16.o $OUT/wstring_inst.o \
  -L$OUT -lxloil_host -lxloil_core '-Wl,-rpath,$ORIGIN/lib' -Wl,--no-undefined 2>&1 | head -20
for lib in core host; do strip --strip-unneeded -o $KIT/lib/libxloil_$lib.so $OUT/libxloil_$lib.so; done
ln -s libxloil_host.so $KIT/lib/libxloil_python.so
cp -r $R/libs/xlOil_Python/Package/xloil $KIT/lib/python/
for name in MyFunctions LiveFunctions Ribbon SaveCheck; do cp $HERE/python/driver/$name.py $KIT/; cp $KIT/xlOil.xll $KIT/$name.xll; done
cp $R/LICENSE* $KIT/lib/ 2>/dev/null
echo "Built for Python $PYVER" > $KIT/lib/python-version
