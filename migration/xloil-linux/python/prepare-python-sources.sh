#!/bin/bash
# dc-vengg: xlOil_Python's sources are UTF-16 with CRLF; the patch is against UTF-8/LF copies.
# usage: prepare-python-sources.sh <xlOil clone>/libs/xlOil_Python <out dir>
set -e
HERE=$(cd "$(dirname "$0")" && pwd); SRC=$1; OUT=$2; mkdir -p "$OUT"; cd "$SRC"
for f in $(find . -name '*.cpp' -o -name '*.h'); do
  mkdir -p "$OUT/$(dirname $f)"
  if file "$f" | grep -q UTF-16; then iconv -f UTF-16 -t UTF-8 "$f" | sed 's/\r$//' | tee "$OUT/$f" >/dev/null; else cp "$f" "$OUT/$f"; fi
done
cd "$OUT" && patch -p1 < "$HERE/xlOil_Python-linux.patch"
