"""Use the project's own equations fixture writer to put two formulas on one line."""
import runpy
import sys
import tempfile
import zipfile

out = sys.argv[1]
sign = sys.argv[2] if len(sys.argv) > 2 else "+"
with tempfile.TemporaryDirectory() as tmp:
    sys.argv[1] = tmp + "/original.xlsx"
    g = runpy.run_path("crates/calc-doc/tests/fixtures/drawing/make-equations.py")

words, math = g["words"], g["math"]
r = g["r"]
left = math(r("1") + r("+") + r("2"))
right = math("<m:borderBox><m:e>" + r("3") + "</m:e></m:borderBox>")
shape = g["block"](2, 1, [left + words(sign) + right],
                   [words("1+2") + words(sign) + words("▭3")])
g["files"]["xl/drawings/drawing1.xml"] = (
    g["drawing"].split("<xdr:oneCellAnchor>")[0] + g["anchor"](1, shape) + "</xdr:wsDr>"
)
with zipfile.ZipFile(out, "w") as book:
    for name, data in g["files"].items():
        book.writestr(name, data)
