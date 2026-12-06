import json, ts, eng, math, struct
from fractions import Fraction as Fr
from a5 import rn, nu_engine
out = []
for name in ('a2.json', 'a1.json'):
    d = json.load(open(name))
    for r, e, x in zip(d['rows'], d['eng'], d['xl']):
        xv, a, b = [ts.f(v) for v in r]
        if b >= 0.25: continue
        n1 = nu_engine(a, b)
        exact = Fr(a) + (Fr(b) - 1) / 2
        u = Fr(math.ulp(n1))
        pos = float((exact - Fr(n1)) / u)
        bm1 = (b - 0.5) - 0.5
        pos_dbl = float((Fr(a) + Fr(0.5 * bm1) - Fr(n1)) / u)
        if abs(abs(pos) - 0.5) < 0.03 or e != x:
            # alt: nu from exact -> RN64 -> RN53
            alt = float(rn(rn(exact, 64), 53))
            # alt2: single rounding of exact
            alt2 = float(rn(exact, 53))
            even = (struct.unpack('>Q', struct.pack('>d', n1))[0] & 1) == 0
            out.append((pos, pos_dbl, eng.ulp(e, x), b, alt != n1, alt2 != n1, even, a))
out.sort()
for p in out: print('exact-eng %+.5f dbl-eng %+.5f d=%3s b=%.4f altdiff=%d alt2diff=%d engEven=%d a=%.3f' % p)
