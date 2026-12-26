#!/bin/bash
# dc-vengg: build xlOil_Python for Linux: libxloil_python.so, the test XLLs, and kit/, the folder for authors.
# Needs build-core.sh and build-host.sh run first (same XLOIL_WORK / XLOIL_OUT / OPT). Output goes to $XLOIL_OUT, which is the
# directory the Rust tests take as XLOIL_LINUX_BUILD.
. "$(dirname "$0")/../env.sh"
PY=$OUT/py; PO=$OUT/py-obj; mkdir -p $PO
[ -f $PY/Main.cpp ] || "$HERE/python/prepare-python-sources.sh" "$R/libs/xlOil_Python" "$PY"
NUMPY=$(python3 -c 'import numpy; print(numpy.get_include())')
PYFLAGS="-I $PY -I $D/pybind11-xloil/include -I $NUMPY -I $(python3 -c 'import sysconfig; print(sysconfig.get_path("include"))')"
# Any CPython that has its shared library: `python3` on PATH decides, or PYLIB.
PYVER=$(python3 -c 'import sys; print("%d.%d" % sys.version_info[:2])')
PYLIB=${PYLIB:--L$(python3 -c 'import sysconfig; print(sysconfig.get_config_var("LIBDIR"))') -lpython$PYVER}
PYSO="-DXLOIL_LIBPYTHON=\"libpython$PYVER.so.1.0\""
# 1. the xlOil_Python objects (COM, image and workbook-linked sources stay out; the ribbon is step 2's)
cd $PY
for s in $(ls *.cpp TypeConversion/*.cpp | grep -v 'PyCOM\|PyRibbon\|PyLogWriter.cpp\|PyImage\|PySource'); do
  o=$PO/$(echo $s | tr / _).o
  if [ ! -f $o ] || [ $s -nt $o ] || [ -n "$FORCE" ]; then echo "g++ $COMMON $PYFLAGS -c $s -o $o 2> $o.err || echo FAIL $s"; fi
done | xargs -P${JOBS:-5} -I{} sh -c '{}' ; for e in $PO/*.err; do [ -s $e ] && grep -l "error" $e; done
cp $HERE/python/host/_host_ribbon.py $HERE/python/host/_host_com.py $HERE/python/host/_host_image.py $R/libs/xlOil_Python/Package/xloil/
# 2. what stands in for PyCOM, PyRibbon and PySource
s=$HERE/python/host/linux_python.cpp; o=$PO/linux_python.o
if [ ! -f $o ] || [ $s -nt $o ] || [ -n "$FORCE" ]; then g++ $COMMON $PYFLAGS -c $s -o $o 2> $o.err || { echo FAIL $s; grep -m5 error: $o.err; exit 1; }; fi
# 3. link
wlibc16_obj; wstring_obj
g++ $LINKFLAGS -o $OUT/libxloil_python.so $PO/*.o $OUT/wlibc16.o $OUT/wstring_inst.o -L$OUT -lxloil_host -lxloil_core $PYLIB -Wl,--no-undefined '-Wl,-rpath,$ORIGIN' 2>&1 \
  | grep "undefined reference" | sed 's/.*undefined reference to .//' | sort -u | head -20
# 4. the test XLL (xlAutoOpen starts xlOil_Python) and the Python module it imports
g++ $COMMON "$PYSO" $LINKFLAGS -o $OUT/xloil_py_test.xll $HERE/python/driver/xloil_py_test.cpp $OUT/wlibc16.o $OUT/wstring_inst.o \
  -L$OUT -lxloil_python -lxloil_host -lxloil_core -Wl,-rpath,$OUT -Wl,--no-undefined 2>&1 | head -20
cp $HERE/python/driver/xloil_py_test.py $OUT/
# the XLL that loads it from its settings file (dc-vengg)
g++ $COMMON $LINKFLAGS -o $OUT/xloil_plugin_test.xll $HERE/python/driver/xloil_plugin_test.cpp $OUT/wlibc16.o $OUT/wstring_inst.o \
  -L$OUT -lxloil_host -lxloil_core -Wl,-rpath,$OUT -Wl,--no-undefined 2>&1 | head -20
# the folder to give to someone who writes add-ins in Python: xlOil.xll, to be copied and renamed, and lib with xlOil
KIT=$OUT/kit; rm -rf $KIT; mkdir -p $KIT/lib/python
g++ $COMMON $LINKFLAGS -s -o $KIT/xlOil.xll $HERE/python/driver/xloil_addin.cpp $OUT/wlibc16.o $OUT/wstring_inst.o \
  -L$OUT -lxloil_host -lxloil_core '-Wl,-rpath,$ORIGIN/lib' -Wl,--no-undefined 2>&1 | head -20
for lib in libxloil libxloil_core libxloil_host libxloil_python; do strip --strip-unneeded -o $KIT/lib/$lib.so $OUT/$lib.so; done
for lib in Functions Utils SQL; do strip --strip-unneeded -o $KIT/lib/xlOil_$lib.so $OUT/xlOil_$lib.so; done
cp -r $R/libs/xlOil_Python/Package/xloil $KIT/lib/python/
python3 "$HERE/../linux-licences.py" mark "$HERE/xlOil-0.22.1-linux-shim.patch" libs/xlOil_Python/Package/xloil "$KIT/lib/python/xloil"
for name in MyFunctions LiveFunctions Ribbon SaveCheck; do cp $HERE/python/driver/$name.py $KIT/; cp $KIT/xlOil.xll $KIT/$name.xll; done
cp $R/LICENSE* $KIT/lib/ 2>/dev/null
echo "Built for Python $PYVER" > $KIT/lib/python-version
