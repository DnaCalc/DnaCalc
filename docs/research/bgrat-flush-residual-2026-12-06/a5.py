import json, ts, eng, math
from fractions import Fraction as Fr
def rn(fr, bits):
    """round a positive/negative Fraction to `bits` significant bits, ties to even; returns Fraction"""
    if fr == 0: return fr
    s = 1 if fr > 0 else -1
    v = abs(fr)
    e = v.numerator.bit_length() - v.denominator.bit_length()
    if Fr(2)**e > v: e -= 1
    scale = Fr(2)**(bits - 1 - e)
    m = v * scale
    fl = m.numerator // m.denominator
    rem = m - fl
    if rem > Fr(1,2) or (rem == Fr(1,2) and fl % 2 == 1): fl += 1
    return s * Fr(fl) / scale
def nu_engine(a, b):
    bm1 = (b - 0.5) - 0.5            # double ops
    t = Fr(a) + Fr(0.5 * bm1)
    return float(rn(rn(t, 64), 53))
def nu_ext(a, b):
    t = Fr(a) + (Fr(b) - 1) / 2      # b-1 exact in 64 bits for these b
    t64 = rn(rn(Fr(b) - Fr(1,2), 64) - Fr(1,2), 64) / 2 + Fr(a)
    return float(rn(rn(t64, 64), 53))
for name in ('a2.json', 'a1.json'):
    d = json.load(open(name))
    nd = 0; both = 0; miss = 0; missd = []
    for r, e, x in zip(d['rows'], d['eng'], d['xl']):
        xv, a, b = [ts.f(v) for v in r]
        n1, n2 = nu_engine(a, b), nu_ext(a, b)
        dif = n1 != n2
        nd += dif
        if e != x:
            miss += 1; missd.append((eng.ulp(e, x), dif))
        if dif and e != x: both += 1
    print(name, 'rows with different nu:', nd, 'misses:', miss, 'both:', both)
    print(missd)
