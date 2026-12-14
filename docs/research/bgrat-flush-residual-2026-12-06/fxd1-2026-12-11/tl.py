"""TOMS-literal binary64 first recurrence step (v = 0.25*(1/nu)**2, (z+bp2n)+1, j and dj stored) on the 25 flat-top runs.
Per run: gap = min margin of Excel's non-zero rows - max margin of its zero rows (> 0 = one offset fits)."""
import sys, json, collections
sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/w3')
from fractions import Fraction as Fr
import dbg as D
U = Fr(2) ** -1074
raw = json.load(open('/home/koderbot/codex-runs/fxd1/w3/raw.json')); F = json.load(open('/home/koderbot/codex-runs/fxd1/w3/feats.json'))
def st(x): return Fr(float(x))
def variants(g):
    b, nu, z, lnx = (D.dbl(g[k]) for k in ('b', 'nu', 'z', 'lnx'))
    d1 = D.ext(g['d1']); sno = D.ext(g['sno'])
    vm = Fr(1, 4) / (nu * nu); j1m = (z + b + 1) * vm; base = d1 * j1m
    rn = st(1 / nu)
    out = {}
    out['model'] = sno
    vs = {'v=.25*st(rn^2)': Fr(1, 4) * st(rn * rn), 'v=st(.25/st(nu^2))': st(Fr(1, 4) / st(nu * nu)), 'v exact': vm, 'v=st(vm)': st(vm)}
    Ks = {'K=st(st(z+b)+1)': st(st(z + b) + 1), 'K=st(z+st(b+1))': st(z + st(b + 1)), 'K exact': z + b + 1}
    for vn, v in vs.items():
        for kn, K in Ks.items():
            for jst in (0, 1):
                j1 = st(K * v) if jst else K * v
                for djst in (0, 1):
                    dj = st(d1 * j1) if djst else d1 * j1
                    out['%s %s%s%s' % (vn, kn, ' st(j)' if jst else '', ' st(dj)' if djst else '')] = sno - base + dj
    return out
runs = collections.OrderedDict()
for w, f in zip(raw, F):
    runs.setdefault(w['run'], []).append((w, f))
score = collections.defaultdict(list)
for run, rs in runs.items():
    marg = collections.defaultdict(lambda: ([], []))
    for w, f in rs:
        if abs(f['m']) > 12: continue
        corr = D.ext(w['g']['corr']); V = variants(w['g']); s0 = V['model']
        for name, s in V.items():
            m = f['m'] + float((abs(corr * s / s0) - abs(corr)) / U)
            marg[name][0 if w['xl'] == '0000000000000000' else 1].append(m)
    for name, (zero, nz) in marg.items():
        gap = (min(nz) if nz else 99) - (max(zero) if zero else -99)
        score[name].append(gap)
res = sorted(((sum(g > 0 for g in v), sum(v) / len(v), k) for k, v in score.items()), reverse=True)
for n, mg, k in res: print('%2d/25 consistent  mean gap %+.3f  %s' % (n, mg, k))
