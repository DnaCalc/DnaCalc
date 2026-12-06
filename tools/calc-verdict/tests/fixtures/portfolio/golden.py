"""Writes golden.json: the vectors every port of classify.py must reproduce (dc-vluns, PF.1).

    python3 golden.py

Run from this directory. Paths in the vectors are relative to the repository root.
"""
import json
import os
import struct

import classify

ROOT = os.path.normpath(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", "..", ".."))
AXES = "crates/calc-func/tests/canaries/BINOM.DIST.axes.json"
PINNED = ["crates/calc-func/tests/witnesses/BINOM.DIST.json", "crates/calc-func/tests/witnesses/ISEVEN.json",
          "crates/calc-func/tests/witnesses/SIN.json"]


def num(x):
    return {"number": "%016x" % struct.unpack("<Q", struct.pack("<d", x))[0]}


def bits(h):
    return {"number": h}


def text(s):
    return {"text": "".join("%04x" % u for u in struct.unpack("<%dH" % (len(s.encode("utf-16-le")) // 2), s.encode("utf-16-le", "surrogatepass")))}


def array(rows, columns, cells):
    return {"array": {"rows": rows, "columns": columns, "cells": cells}}


VALUES = [
    num(0.0), num(-2.5), {"logical": True}, {"logical": False}, text(""), text("12"), text(" -1.5e3 "),
    text(".5"), text("1,000"), text("0x3ff0000000000000"), text("TRUE"), {"text": "d800"}, {"empty": True},
    {"missing": True}, {"error": "div0"}, {"error": "getting_data"},
    array(1, 1, [num(1.0)]), array(1, 3, [num(1.0), text("a"), {"empty": True}]),
    array(2, 1, [num(1.0), num(2.0)]), array(2, 2, [num(1.0), num(2.0), num(3.0), {"error": "na"}]),
]

NUMBERS = [
    "0000000000000000", "8000000000000000", "0000000000000001", "800fffffffffffff", "0010000000000000",
    "3fefffffffffffff", "3ff0000000000000", "bff0000000000000", "3ff8000000000000", "4000000000000000",
    "41dfffffffc00000", "41e0000000000000", "41e0000000100000", "432fffffffffffff", "4340000000000000",
    "c340000000000000", "7e6fffffffffffff", "7e70000000000000", "7fefffffffffffff", "ffefffffffffffff",
    "4330000000000001", "432ffffffffffffe", "3fe0000000000000",
    "7ff005419221015d", "7ff8000000000000", "fff8000000000001", "7ff0000000000000", "fff0000000000000",
]

RESULTS = [num(0.25), num(-0.0), {"error": "num"}, {"logical": False}, text("x"), {"empty": True},
           array(1, 2, [num(1.0), num(2.0)])]

CELLS = [
    [num(3.0), num(10.0), num(0.3), {"logical": False}],
    [num(-1.0), num(10.0), num(0.3), {"logical": True}],
    [num(11.0), num(10.0), num(0.3), num(1.0)],
    [num(10.0), num(10.0), num(0.5), num(0.0)],
    [num(0.0), num(10.0), num(0.5), num(0.0)],
    [num(9.0), num(10.0), num(0.5), num(1.0)],
    [num(2.5), num(100.0), num(0.0), num(0.0)],
    [num(1.0), num(100.0), num(0.0), num(0.0)],
    [num(30.0), num(100.0), num(1e-5), num(0.0)],
    [num(4094.0), num(4096.0), num(1 - 2.0 ** -12), num(0.0)],
    [num(5.0), num(2.0 ** 31), num(0.5), num(1.0)],
    [num(1e6), num(2e6), num(0.5), num(1.0)],
    [num(10.0), num(100.0), num(1.5), num(0.0)],
    [num(10.0), num(100.0), num(-0.5), num(0.0)],
    [num(10.0), num(100.0), num(1.0), num(0.0)],
    [num(80.0), num(100.0), num(0.3), num(0.0)],
    [num(10.0), num(100.0), num(0.3), num(0.0)],
    [text("3"), num(10.0), num(0.3), num(0.0)],
    [num(3.0), num(10.0), num(0.3), {"missing": True}],
    [num(3.0), num(10.0), num(0.3)],
]


def main():
    axes = classify.Axes(os.path.join(ROOT, AXES))
    out = {
        "classifier": classify.CLASSIFIER,
        "kinds": [{"value": v, "kind": classify.kind(classify.typed(v))} for v in VALUES],
        "strata": [{"number": h, "stratum": classify.stratum(*classify.number(int(h, 16))[1:])} for h in NUMBERS],
        "results": [{"value": v, "class": classify.result_class(classify.typed(v))} for v in RESULTS],
        "cells": [{"axes": AXES, "args": a, "cell": (lambda c: list(c) if c else None)(axes.cell([classify.typed(x) for x in a]))}
                  for a in CELLS],
        "axes": {"path": AXES, "cells": 4 * 9 * 8 * 2, "declared": len(axes.declared_cells())},
        "measures": [],
    }
    for path in PINNED:
        use_axes = axes if "BINOM.DIST" in path else None
        m = classify.measure(classify.load(os.path.join(ROOT, path)), use_axes)
        m.pop("cover")
        out["measures"].append({"path": path, "axes": AXES if use_axes else None, "measure": m})
    with open("golden.json", "w", encoding="utf-8") as f:
        json.dump(out, f, indent=1)
        f.write("\n")
    print("golden.json: %d kinds, %d strata, %d results, %d cells, %d measures" % (
        len(out["kinds"]), len(out["strata"]), len(out["results"]), len(out["cells"]), len(out["measures"])))


if __name__ == "__main__":
    main()
