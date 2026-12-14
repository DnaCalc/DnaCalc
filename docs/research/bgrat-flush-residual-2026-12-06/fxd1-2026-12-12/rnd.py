"""Exact round-to-nearest-even of Fractions to p-bit mantissas (no exponent limits besides binary64 subnormals for p=53)."""
from fractions import Fraction as Fr
import math, struct
def rn(v, p=53):
    if v == 0: return Fr(0)
    s = -1 if v < 0 else 1; v = abs(v)
    e = math.floor(math.log2(v.numerator) - math.log2(v.denominator))
    while Fr(2) ** e > v: e -= 1
    while Fr(2) ** (e + 1) <= v: e += 1
    if p == 53: e = max(e, -1022)
    q = Fr(2) ** (e - p + 1)
    n = v / q; fl = n.numerator // n.denominator; r = n - fl
    if r > Fr(1, 2) or (r == Fr(1, 2) and fl % 2 == 1): fl += 1
    return s * fl * q
def rn53(v): return rn(v, 53)
def rn64(v): return rn(v, 64)
def tof(v): return float(v)
