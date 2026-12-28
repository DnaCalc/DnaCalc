"""How far each system's mathematics library is from the right answer.

    python3 -I library.py examples.tsv arm=PATH/own-system.tsv.gz x86=PATH/rosetta-system.tsv.gz ...

Reads what `machine-probe system` wrote on several machines (the same questions everywhere), prints a table in Markdown,
and writes the examples: for each function the questions the first machine misses by most, with every machine's answer.
Needs gmpy2 (`pip install gmpy2`): the right answer is calculated with 200 bits and rounded once.
"""

import collections
import gzip
import struct
import sys

import gmpy2 as g
from gmpy2 import mpfr

EXAMPLES = 8
RIGHT = {
    "sin": g.sin, "cos": g.cos, "tan": g.tan, "asin": g.asin, "acos": g.acos, "atan": g.atan,
    "sinh": g.sinh, "cosh": g.cosh, "tanh": g.tanh,
    "asinh by the C library": g.asinh, "acosh by the C library": g.acosh, "atanh by the C library": g.atanh,
    "exp": g.exp, "exp2": g.exp2, "expm1": g.expm1,
    "log": g.log, "log near 1": g.log, "log2": g.log2, "log10": g.log10, "log1p": g.log1p,
    "cbrt": g.cbrt, "tgamma": g.gamma, "lgamma": lambda x: g.lgamma(x)[0], "erf": g.erf, "erfc": g.erfc,
    "pow": lambda x, y: x**y, "atan2": g.atan2, "hypot": g.hypot,
}
g.get_context().precision = 200
DOUBLE = g.context(precision=53, emax=1024, emin=-1073, subnormalize=True)


def number(bits):
    return struct.unpack(">d", bytes.fromhex(bits))[0]


def place(value):
    """The number's place among all doubles, so that neighbours differ by 1 (one ULP)."""
    bits = struct.unpack(">q", struct.pack(">d", value))[0]
    return bits if bits >= 0 else -(bits & 0x7FFFFFFFFFFFFFFF)


def nearest(exact):
    with g.context(DOUBLE):
        return float(+exact)


def main(examples, machines):
    names = [name for name, _ in machines]
    files = [gzip.open(path, "rt") for _, path in machines]
    asked = collections.Counter()
    wrong = [collections.Counter() for _ in machines]
    most = [collections.Counter() for _ in machines]
    kept = collections.defaultdict(list)
    for lines in zip(*files, strict=True):
        rows = [line.rstrip("\n").split("\t") for line in lines]
        function, a, b, _ = rows[0]
        assert all(row[:3] == rows[0][:3] for row in rows), "the machines were asked different questions"
        asked[function] += 1
        answers = [row[3] for row in rows]
        right = nearest(RIGHT[function](*(mpfr(number(x)) for x in (a, b) if x)))
        away = [abs(place(number(answer)) - place(right)) for answer in answers]
        for i, ulp in enumerate(away):
            wrong[i][function] += ulp > 0
            most[i][function] = max(most[i][function], ulp)
        if any(away):
            # The simplest arguments first: they are the easiest to ask a program.
            simple = -sum(len(x) - len(x.rstrip("0")) for x in (a, b))
            kept[function].append((-away[0], simple, a, b, struct.pack(">d", right).hex(), answers))
    print("| Function | " + " | ".join(names) + " |\n|---|" + "---:|" * len(names))
    for function, count in asked.items():
        cells = [f"{100 * w[function] / count:.2f}% ({m[function]})" if w[function] else "0" for w, m in zip(wrong, most)]
        print(f"| {function} | " + " | ".join(cells) + " |")
    with open(examples, "w", encoding="utf-8", newline="\n") as out:
        print("function", "x", "y", "right", *names, sep="\t", file=out)
        for function, rows in kept.items():
            for _, _, a, b, right, answers in sorted(rows)[:EXAMPLES]:
                print(function, a, b, right, *answers, sep="\t", file=out)


if __name__ == "__main__":
    main(sys.argv[1], [argument.split("=", 1) for argument in sys.argv[2:]])
