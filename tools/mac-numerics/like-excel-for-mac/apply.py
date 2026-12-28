#!/usr/bin/env python3
"""A trial, not part of DNA Calc: changes the calc-func of a COPY of the repository so that every step is rounded once and the
system's mathematics library answers for the x87 instructions (single.rs here). `apply.py COPY`. It stops when the source no
longer looks as expected."""
import pathlib, re, shutil, sys

here = pathlib.Path(__file__).resolve().parent
folder = pathlib.Path(sys.argv[1]) / "crates/calc-func/src/ported/excel_numeric"
if folder.resolve().is_relative_to(here.parents[2]):
    sys.exit("not in the repository itself: give a copy")
shutil.copy(here / "single.rs", folder)


def change(name, changes):
    path = folder / name
    text = path.read_text(encoding="utf-8")
    for before, after, times in changes:
        text, found = re.subn(before, after, text, flags=re.S)
        if found != times:
            sys.exit(f"{name}: {before} found {found} times, not {times}")
    path.write_text(text, encoding="utf-8")


change("mod.rs", [
    (r"\nmod soft87;", "\nmod soft87;\nmod single;", 1),
    # No processor's own x87, and Single where a software model would answer.
    (r"const fn keeps_64_bits\(\) -> bool \{\s*true", "const fn keeps_64_bits() -> bool {\n    false", 1),
    (r"type InPlaceOfTheProcessor = Soft(Amd|Intel);", "type InPlaceOfTheProcessor = single::Single;", 2),
    (r"=> Soft(Amd|Intel)::\$op", "=> single::Single::$op", 2),
    (r"sin_with::<Native>\(x\)\n", "x.sin()\n", 1),
    (r"cos_with::<Native>\(x\)\n", "x.cos()\n", 1),
    (r"\btan_with::<Native>\(x\)\n", "x.tan()\n", 1),
    # The library's atan needs no reduction to |x| <= 1.
    (r"let magnitude = x\.abs\(\);\n    if magnitude <= 1\.0 \{", "let magnitude = x.abs();\n    if true {", 1),
])
change("x87_chains.rs", [
    (r"pow2_excel_exp::<F>\(&F::mul\(t, &ext_l2e\(\), CW\)\)", "super::single::exp(t)", 1),
])
# Reading a typed number and rounding to 15 digits keep their long arithmetic: with single rounding 0.00275 is read as its
# neighbour, and Excel for Mac reads it right.
change("round15.rs", [
    (r"use super::\{Fpu, Native\};", "use super::{Fpu, SoftAmd as Native};", 1),
])
