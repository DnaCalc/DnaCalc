"""s_no recurrences in Python: extended (the engine's) and variants."""
from fractions import Fraction as Fr
from rnd import rn53, rn64
def sno(d, P=rn64, S=rn64, dstore=rn53, cstore=rn53, kmax=30, eps=Fr(2) ** -52, terms=False, jstore=None, djstore=None, sstore=None):
    b, z, nu, lnx = d['b'], d['z'], d['nu'], d['lnx']
    one = Fr(1)
    v = P(Fr(1, 4) / P(nu * nu)); t2 = P(P(Fr(1, 4) * lnx) * lnx)
    j = Fr(0); s_no = Fr(0); t = one; cn = one; n2 = Fr(0); c = [None] * 32; dd = [None] * 32; out = []
    for k in range(1, kmax + 1):
        bp2n = P(b + n2); bp1 = P(bp2n + 1); fac = P(bp2n * bp1)
        rhs = P(P(z + bp1) * t)
        j = P(P(P(fac * j) + rhs) * v)
        if jstore: j = jstore(j)
        n2 = n2 + 2; t = P(t * t2)
        div = P(n2 * P(n2 + 1)); cn = cstore(P(cn / div)); c[k] = cn
        s = Fr(0)
        if k != 1:
            coef = P(b - k)
            for i in range(1, k):
                prod = P(P(coef * c[i]) * dd[k - i]); s = dstore(P(s + prod)); coef = P(coef + b)
        bcn = dstore(P(b * cn)); lead = dstore(P(bcn - cn)); dd[k] = dstore(P(lead + P(s / k)))
        dj = P(dd[k] * j)
        if djstore: dj = djstore(dj)
        s_no = S(s_no + dj)
        if sstore: s_no = sstore(s_no)
        out.append((dd[k], j, dj))
        if abs(dj) <= eps * abs(s_no): break
    return (s_no, out) if terms else s_no
