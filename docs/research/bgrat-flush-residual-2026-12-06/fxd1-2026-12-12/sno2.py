"""s_no with single-point store options."""
from fractions import Fraction as Fr
from rnd import rn53, rn64
I = lambda v: v
def sno(d, vst=I, t2st=I, zbst=I, rhsst=I, facst=I, jst=I, nn=I, eps=Fr(2) ** -52, form='toms', d1form=None, dkform=None):
    P = rn64
    b, z, nu, lnx = d['b'], d['z'], d['nu'], d['lnx']
    if form == 'toms': v = vst(P(Fr(1, 4) / nn(P(nu * nu))))
    elif form == 'div4': t4 = nn(P(P(4 * nu) * nu)); v = None
    t2 = t2st(P(P(Fr(1, 4) * lnx) * lnx))
    j = Fr(0); s_no = Fr(0); t = Fr(1); cn = Fr(1); n2 = Fr(0); c = [None] * 32; dd = [None] * 32
    for k in range(1, 31):
        bp2n = P(b + n2); bp1 = P(bp2n + 1); fac = facst(P(bp2n * bp1))
        rhs = rhsst(P(zbst(P(z + bp1)) * t))
        j = P(P(fac * j) + rhs); j = jst(P(j * v) if form == 'toms' else P(j / t4))
        n2 = n2 + 2; t = P(t * t2)
        div = P(n2 * P(n2 + 1)); cn = rn53(P(cn / div)); c[k] = cn
        s = Fr(0)
        if k != 1:
            coef = P(b - k)
            for i in range(1, k):
                prod = P(P(coef * c[i]) * dd[k - i]); s = rn53(P(s + prod)); coef = P(coef + b)
        bcn = rn53(P(b * cn)); lead = rn53(P(bcn - cn)); dd[k] = rn53(P(lead + P(s / k)))
        if k == 1 and d1form: dd[k] = d1form(b, cn)
        if k > 1 and dkform: dd[k] = dkform(b, cn, s, k)
        dj = P(dd[k] * j); s_no = P(s_no + dj)
        if abs(dj) <= eps * abs(s_no): break
    return s_no
