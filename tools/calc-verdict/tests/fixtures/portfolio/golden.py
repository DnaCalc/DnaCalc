"""Writes golden.json: the vectors every port of classify.py must reproduce (dc-vluns, PF.1), and
witness-set-2.vector.jsonl: a version 2 witness set every reader must accept with the ids it
holds and write back byte for byte (dc-yd5jd, PF.2a). The vector's answers are made up to exercise
the format; its reading says so, and its function name is no Excel function.

    python3 golden.py

Run from this directory. Paths in the vectors are relative to the repository root.
"""
import json
import os
import struct

import classify
import witness_set

ROOT = os.path.normpath(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", "..", ".."))
AXES = "crates/calc-func/tests/canaries/BINOM.DIST.axes.json"
VARIADIC_AXES = "crates/calc-func/tests/canaries/SUM.axes.json"
PRODUCT_AXES = "crates/calc-func/tests/canaries/PRODUCT.axes.json"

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


# Rows for the names product and smallest (PRODUCT's axes).
PRODUCTS = [[num(2.0)], [num(0.0), num(5.0)], [num(1e308), num(10.0), num(0.0)], [num(1e200), num(1e200)],
            [num(1e-200), num(1e-200)], [num(1e-200), num(1e-120)], [num(-3.0), num(0.5), num(-4.0)],
            [num(-0.5), num(0.25)], [num(1e300), num(1e10), num(-1e-9)]]

# Rows of a variadic file with both forms (SUM's axes): its positions are the first three
# arguments and the last; a literal is never blank or missing.
VARIADIC = [
    ([num(1.0)], None),
    ([num(0.0), num(0.0)], None),
    ([num(1e16), num(1.0), num(-1e16)], None),
    ([num(1e308), num(1e308)], None),
    ([num(1e308), num(1e308), num(-1e308)], None),
    ([num(0.1), num(0.2), num(-0.3)], None),
    ([num(1.0), num(2.0), num(3.0), num(4.0), num(5.0)], None),
    ([num(1.0), text("2"), {"logical": True}, num(4.0), text("5")], ["cell", "literal", "literal", "cell", "literal"]),
    ([{"empty": True}, {"missing": True}, num(-2.5)], ["literal", "literal", "cell"]),
    ([array(1, 3, [num(1.0), text("2"), {"logical": True}])], ["literal"]),
    ([array(1, 3, [num(1.0), text("2"), {"logical": True}]), {"error": "na"}], ["cell", "cell"]),
]

VECTOR_READINGS = [
    {"bitness": "64-bit", "capture_date": "2026-12-06", "cpu": {"brand": "a CPU brand string", "family": "25",
     "model": "96", "vendor": "AuthenticAMD"}, "excel_build": "16.0.20131.20000", "id": "r1",
     "invocation": {"date_system": "1900", "input_transport": "cell_value2_bulk"}, "os": "Windows",
     "provenance": {"locator": "format test vector; not an Excel reading"}},
    {"id": "r2", "provenance": {"locator": "format test vector; not an Excel reading"}},
]
VECTOR_ROWS = [
    ([text("0x3ff0000000000000")], None, num(18.0), "r1", [], ["pair"]),
    ([{"text": "d800000d000a"}], None, {"text": "dc00"}, "r1", [], ["edge:text=lone surrogate"]),
    ([num(1.0), {"missing": True}, {"logical": True}], ["cell", "cell", "literal"], {"error": "getting_data"},
     "r1", [], ["cell", "lesson:literal-coercion"]),
    ([array(2, 2, [num(1.0), text(""), {"empty": True}, {"error": "na"}])], None,
     array(1, 2, [num(-0.0), {"logical": False}]), "r2", [], ["representative"]),
    ([{"empty": True}], None, {"empty": True}, "r1", [("r2", num(0.0))], ["conflict", "regression"]),
]


def vector_lines():
    """The vector in the byte form calc-verdict writes: header fields in the specification's order,
    row fields in theirs, every other object with its keys sorted."""
    c = witness_set.canonical
    header = '{"format":"dnacalc-witness-set/2","profile":"canary/1","function":"FORMAT.VECTOR","aliases":[],' \
             '"readings":%s}' % c(VECTOR_READINGS)
    lines = [header]
    contexts = {r["id"]: r.get("invocation", {}) for r in VECTOR_READINGS}
    for args, forms, expected, reading, other, why in VECTOR_ROWS:
        fields = ['"id":%s' % c(witness_set.row_id("FORMAT.VECTOR", args, forms, contexts[reading])),
                  '"args":%s' % c(args)]
        if forms:
            fields.append('"forms":%s' % c(forms))
        fields += ['"expected":%s' % c(expected), '"reading":%s' % c(reading)]
        if other:
            fields.append('"other":[%s]' % ",".join('{"reading":%s,"expected":%s}' % (c(r), c(e)) for r, e in other))
        fields.append('"why":%s' % c(why))
        lines.append("{%s}" % ",".join(fields))
    return "".join(line + "\n" for line in lines)


def main():
    with open("witness-set-2.vector.jsonl", "w", encoding="utf-8", newline="") as f:
        f.write(vector_lines())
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
    variadic = classify.Axes(os.path.join(ROOT, VARIADIC_AXES))
    rows = [([classify.typed(x) for x in a], f, ("number", 0.0, 0)) for a, f in VARIADIC]
    out["variadic"] = {
        "axes": VARIADIC_AXES,
        "declared": len(variadic.declared_cells()),
        "literal_kinds": [{"value": v, "kind": classify.kind(classify.typed(v), "literal")} for v in VALUES],
        "rows": [{"args": a, "forms": f,
                  "positions": variadic.positions(len(a)),
                  "cell": (lambda c: list(c) if c else None)(variadic.cell([classify.typed(x) for x in a]))}
                 for a, f in VARIADIC],
        "measure": {k: v for k, v in classify.measure(rows, variadic).items() if k != "cover"},
    }
    product = classify.Axes(os.path.join(ROOT, PRODUCT_AXES))
    out["variadic"]["products"] = {
        "axes": PRODUCT_AXES,
        "declared": len(product.declared_cells()),
        "rows": [{"args": a, "cell": (lambda c: list(c) if c else None)(product.cell([classify.typed(x) for x in a]))}
                 for a in PRODUCTS],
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
