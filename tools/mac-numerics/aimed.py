"""Questions for a mathematics library, aimed at where two versions of it would first give different answers.

    python3 -I aimed.py questions OUT.tsv             the same file on every machine; needs gmpy2
    python3 -I aimed.py compare NAME=ANSWERS.tsv.gz   where the machines differ, and how many answers each has right

Random questions rarely come near the places where a small change shows. These do: right answers that lie almost in the middle
between two numbers, numbers beside the edges of tables (few binary digits, and the neighbours), multiples of pi/2 and of the
logarithm of 2, arguments near 0 and 1, and the ends of the range. `machine-probe library` answers them.
"""

import collections
import gzip
import itertools
import math
import multiprocessing
import random
import struct
import sys

import gmpy2 as g
from gmpy2 import mpfr

sys.path.insert(0, __file__.rpartition("/")[0] or ".")
from library import RIGHT, nearest, place  # noqa: E402

MIDDLES = 500_000
KEPT = 1_000


def hexed(x):
    return struct.pack(">d", x).hex()


def beside(x, ulps):
    """x and its neighbours."""
    if not math.isfinite(x) or x == 0:
        return [x]
    bits = struct.unpack(">q", struct.pack(">d", x))[0]
    near = (struct.unpack(">d", struct.pack(">q", bits + step))[0] for step in range(-ulps, ulps + 1))
    return [y for y in near if math.isfinite(y)]


def drawn(r, low, high):
    return math.ldexp(1 + r.getrandbits(52) / 2**52, r.randint(low, high))


# What is drawn when a middle is looked for: the powers of two of the arguments, and whether they are negative too.
RANGES = {
    "sin": (-8, 20, True), "cos": (-8, 20, True), "tan": (-8, 20, True), "asin": (-10, -1, True), "acos": (-10, -1, True),
    "atan": (-8, 8, True), "sinh": (-8, 8, True), "cosh": (-8, 8, True), "tanh": (-8, 3, True), "exp": (-10, 8, True),
    "exp2": (-10, 9, True), "expm1": (-10, 8, True), "log": (-40, 40, False), "log2": (-40, 40, False),
    "log10": (-40, 40, False), "log1p": (-10, 40, False), "cbrt": (-20, 20, True),
}


def middles(name, r):
    """The questions whose right answer is nearest to the middle between two numbers, and how near, in ULP."""
    low, high, negative = RANGES[name]
    found = []
    for _ in range(MIDDLES):
        x = drawn(r, low, high) * (r.choice((-1, 1)) if negative else 1)
        right = RIGHT[name](mpfr(x))
        if right == 0:
            continue
        scaled = g.mul_2exp(abs(right), 53 - g.get_exp(right))
        found.append((abs(scaled - g.floor(scaled) - 0.5), x))
    found.sort()
    return [x for _, x in found[:KEPT]]


def edges(name, r):
    low, high, negative = RANGES[name]
    numbers = [0.0, 1.0, 0.5, 2.0, 5e-324, 2.2250738585072014e-308, 1.7976931348623157e308]
    # Every number of seven binary digits, with its neighbours: where one row of a table ends and the next begins.
    for power, head in itertools.product(range(max(low, -9), min(high, 9) + 1), range(64)):
        numbers += beside(math.ldexp(1 + head / 64, power), 1)
    numbers += [drawn(r, -60, -8) for _ in range(500)]
    if name in ("sin", "cos", "tan"):
        for k in [*range(1, 400), *(r.getrandbits(r.randint(9, 48)) for _ in range(600))]:
            numbers += beside(float(k * g.const_pi() / 4), 2)
        numbers += [drawn(r, 20, 1023) for _ in range(3000)]
    if name in ("exp", "expm1", "sinh", "cosh", "tanh", "exp2"):
        unit = mpfr(1) if name == "exp2" else g.log(mpfr(2))
        for k in range(1, 1100):
            numbers += beside(float(k * unit / 2), 1) + beside(float(k * unit / 128), 1)
        for edge in (745.1332191019411, 745.1332191019412, 708.3964185322641, 709.782712893384, 710.4758600739439, 1022.0, 1024.0, 1074.0, 1075.0):
            numbers += beside(edge, 3)
    if name.startswith("log"):
        around = 0.0 if name == "log1p" else 1.0
        numbers += [around + drawn(r, -50, -2) * r.choice((-1, 1)) for _ in range(3000)]
        numbers += [drawn(r, -1022, 1023) for _ in range(1500)]
        base = {"log2": 2, "log10": 10}.get(name)
        if base:
            numbers += [x for k in range(-300, 300) for x in beside(float(mpfr(base) ** k), 1)]
    if name in ("asin", "acos"):
        numbers += [1 - drawn(r, -52, -2) for _ in range(3000)]
    if name in ("atan", "cbrt"):
        numbers += [drawn(r, -1022, 1023) for _ in range(1500)]
    return [y for x in numbers for y in ((x, -x) if negative else (x,))]


def of_one_argument(name):
    r = random.Random(name)
    return [
        "\t".join((name, kind, hexed(x), ""))
        for kind, numbers in (("middle", middles(name, r)), ("edge", edges(name, r)))
        for x in dict.fromkeys(numbers)
    ]


def questions(path):
    r = random.Random(20261228)
    with multiprocessing.Pool() as pool, open(path, "w", encoding="ascii", newline="\n") as out:
        for lines in pool.imap(of_one_argument, RANGES):
            print(*lines, sep="\n", file=out)
        whole = [float(n) for n in range(-12, 13)] + [0.5, -0.5, 1.5, 1 / 3, 0.25]
        for _ in range(8000):
            x, y = drawn(r, -6, 10), r.choice(whole) if r.random() < 0.5 else drawn(r, -6, 5) * r.choice((-1, 1))
            print("pow", "ordinary", hexed(x), hexed(y), sep="\t", file=out)
        for _ in range(3000):
            x = 1 + drawn(r, -30, -6) * r.choice((-1, 1))
            print("pow", "edge", hexed(x), hexed(drawn(r, 3, 25)), sep="\t", file=out)
        for _ in range(8000):
            x, y = (drawn(r, -12, 12) * r.choice((-1, 1)) for _ in range(2))
            print("atan2", "ordinary", hexed(x), hexed(y), sep="\t", file=out)


def compare(machines):
    names = [name for name, _ in machines]
    asked = collections.Counter()
    differ, wrong, far = (collections.defaultdict(collections.Counter) for _ in range(3))
    for lines in zip(*(gzip.open(path, "rt") for _, path in machines), strict=True):
        rows = [line.rstrip("\n").split("\t") for line in lines]
        name, kind, a, b, _ = rows[0]
        assert all(row[:4] == rows[0][:4] for row in rows), "the machines were asked different questions"
        asked[name, kind] += 1
        x, y = (struct.unpack(">d", bytes.fromhex(bits))[0] if bits else None for bits in (a, b))
        answers = [struct.unpack(">d", bytes.fromhex(row[4]))[0] for row in rows]
        right = nearest(RIGHT[name](mpfr(x)) if y is None else RIGHT[name](mpfr(x), mpfr(y)))
        for machine, (row, answer) in enumerate(zip(rows, answers)):
            if math.isnan(answer) != math.isnan(right) or (answer != right and not math.isnan(right)):
                wrong[name, kind][machine] += 1
                if math.isfinite(answer) and math.isfinite(right):
                    far[name, kind][machine] = max(far[name, kind][machine], abs(place(answer) - place(right)))
            for other in range(machine):
                differ[other, machine][name, kind] += row[4] != rows[other][4]
    print("| Function | Questions | " + " | ".join(names) + " |\n|---|---:|" + "---:|" * len(names))
    for key, count in asked.items():
        print(f"| {key[0]}, {key[1]} | {count} | " + " | ".join(f"{wrong[key][m]} ({far[key][m]})" for m in range(len(names))) + " |")
    print(f"\n{sum(asked.values())} questions. Pairs of machines that answer otherwise:")
    for (one, two), counts in sorted(differ.items()):
        parts = ", ".join(f"{name} {kind} {n}" for (name, kind), n in counts.items() if n)
        print(f"{names[one]} and {names[two]}: {sum(counts.values())}" + (f" ({parts})" if parts else ""))


if __name__ == "__main__":
    if sys.argv[1] == "questions":
        questions(sys.argv[2])
    else:
        compare([argument.split("=", 1) for argument in sys.argv[2:]])
