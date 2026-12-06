"""Score 'running exponent' forms of the correction prefactor against Excel's flush patterns (d1.json)."""
import json, sys, itertools, struct
import ts
from fractions import Fraction as Fr
import mpmath as mp
from d2 import run_dbg, ext, U, THR
mp.mp.prec = 200
def fd(hx): return struct.unpack('>d', bytes.fromhex(hx))[0]
def rn53(v):
    """round an mp.mpf / Fraction to binary64 (nearest even)"""
    if isinstance(v, Fr): return v.numerator / v.denominator   # python int division rounds correctly
    return float(v)                                             # mpmath -> float is correctly rounded
def tofr(v): return Fr(*mp.mpf(v).as_integer_ratio()) if not isinstance(v, (float, Fr)) else Fr(v)
def mpf(x): return mp.mpf(x) if isinstance(x, float) else mp.mpf(x.numerator) / mp.mpf(x.denominator)
def exp_running(start, terms, comp=True):
    s = start
    for t in terms: s = rn53(Fr(s) - Fr(t))
    dropped = rn53(Fr(start) - sum(Fr(t) for t in terms) - Fr(s))
    factor = rn53(Fr(1) + Fr(dropped)) if comp else 1.0
    e = rn53(mp.exp(mp.mpf(s)))
    return rn53(Fr(e) * Fr(factor))
d = json.load(open(sys.argv[1] if len(sys.argv) > 1 else 'd1.json'))
out, dbg = run_dbg(d['rows'])
xlflush = [v == '0000000000000000' for v in d['xl']]
engflush = [v == '0000000000000000' for v in out]
print('engine agrees on', sum(a == b for a, b in zip(xlflush, engflush)), 'of', len(xlflush))
def score(name, corrfn):
    ok = 0
    for g, xf in zip(dbg, xlflush):
        c = corrfn(g)
        fl = abs(c) < THR
        ok += (fl == xf)
    print('%-58s %d' % (name, ok)); sys.stdout.flush()
    return ok
# exact reference using the engine's stored inputs: checks the harness (should be ~ engine's count)
def cur(g):
    lp, z, lnnu, lnb = fd(g['logpower']), fd(g['z']), fd(g['lnnu']), fd(g['lnbeta'])
    num = rn53(mp.exp(mp.mpf(lp)))
    den = mp.exp(mp.mpf(lnnu) + mp.mpf(lnb))
    pref = mp.exp(-mp.mpf(z)) * mp.mpf(num) / den
    return tofr(pref) * ext(g['ssum'])
score('current model re-derived (num stored)', cur)
def exact_all(g):
    lp, z, lnnu, lnb = fd(g['logpower']), fd(g['z']), fd(g['lnnu']), fd(g['lnbeta'])
    pref = mp.exp(mp.mpf(lp) - mp.mpf(z) - mp.mpf(lnnu) - mp.mpf(lnb))
    return tofr(pref) * ext(g['ssum'])
score('exact exp of stored logs, ext product', exact_all)
names = ['lp', 'z', 'lnnu', 'lnb']
def getq(g):
    return {'lp': fd(g['logpower']), 'z': -fd(g['z']), 'lnnu': -fd(g['lnnu']), 'lnb': -fd(g['lnbeta'])}
best = []
for order in itertools.permutations(names):
    for comp in (True, False):
        for st_final in (False, True):
            def f(g, order=order, comp=comp, st_final=st_final):
                q = getq(g)
                pref = exp_running(q[order[0]], [-q[n] for n in order[1:]], comp)
                c = Fr(pref) * ext(g['ssum'])
                return c
            if st_final: continue
            best.append((score('running %s comp=%d' % ('-'.join(order), comp), f), order, comp))
