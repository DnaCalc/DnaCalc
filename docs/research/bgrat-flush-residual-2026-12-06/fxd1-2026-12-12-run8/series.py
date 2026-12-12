"""The bgrat j_0 = 0 series in x87 long double (vectorised), mirroring x87_chains.rs beta_bgrat; variants by switches."""
import sys; sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/w12')
import numpy as np
from ld import D, LD, st, score
I = lambda v: v
def series(eps=15e-15, S=None, kmax=30):
    S = S or {}
    g = lambda k: S.get(k, I)
    b, nu, z, lnx = D['b'], D['nu'], D['z'], D['lnx']
    one, two = LD(1), LD(2)
    nn = g('nn')(nu * nu)
    v = g('v')(LD(0.25) / nn) if 'vform' not in S else S['vform'](nu, z, lnx)
    t2 = g('t2')((LD(0.25) * lnx) * lnx)
    n = len(b)
    j_no = np.zeros(n, LD); s_no = np.zeros(n, LD); t = np.ones(n, LD); cn = LD(1); n2 = LD(0)
    c = [None] * (kmax + 1); d = [None] * (kmax + 1)
    active = np.ones(n, bool)
    for k in range(1, kmax + 1):
        bp2n = b + n2
        bp2n_p1 = g('bp1')(bp2n + one)
        fac = bp2n * bp2n_p1
        rhs = g('rhs')(g('zb1')(z + bp2n_p1) * t)
        jn = g('j')((fac * j_no + rhs) * v)
        n2 = n2 + two
        t = g('t')(t * t2)
        divisor = n2 * (n2 + one)
        cn = LD(np.float64(cn / divisor)); c[k] = cn
        s = np.zeros(n, LD)
        if k != 1:
            coef = b - LD(k)
            for i in range(1, k):
                prod = (coef * c[i]) * d[k - i]
                s = st(s + prod)
                coef = coef + b
        b_cn = st(b * cn)
        lead = st(b_cn - cn)
        dk = st(lead + s / LD(k)) if 'dform' not in S else S['dform'](k, b, cn, s, c, d)
        d[k] = dk
        dj = g('dj')(dk * jn)
        s_new = g('sum')(s_no + dj)
        rule = S.get('rule', 'new')
        if rule == 'new': stop = np.abs(dj) <= LD(eps) * np.abs(s_new)
        elif rule == 'old': stop = np.abs(dj) <= LD(eps) * np.abs(s_no)
        elif rule == 'new_strict': stop = np.abs(dj) < LD(eps) * np.abs(s_new)
        if k == 1 and rule == 'old': stop = np.zeros(n, bool)
        add = active & ~stop if S.get('excl') else active
        j_no = np.where(add, jn, j_no)
        s_no = np.where(add, s_new, s_no)
        active = active & ~stop
        if not active.any(): break
    return s_no
if __name__ == '__main__':
    for eps in (15e-15, 1e-15):
        s = series(eps)
        print('eps', eps, 'equal to engine s_no', int(np.sum(s == D['sno_x'])), 'of', len(s))
