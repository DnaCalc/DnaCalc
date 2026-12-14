"""Add log-beta partial-sum rounding features to feats.json -> feats2.json"""
import sys, json
sys.path.insert(0, '/home/koderbot/codex-runs/fbl5/pylib'); sys.path.insert(0, '.')
from fractions import Fraction as Fr
import dbg as D
T = Fr(2) ** 52
def st(x): return Fr(float(x))
R = json.load(open('feats.json')); i = 0
for fn in ['f2.json', 'f4.json', 'f5.json']:
    d = json.load(open('/home/koderbot/codex-runs/fbl5/w/' + fn)); W = 2 * d['K'] + 1
    out, recs = D.run(d['rows'])
    for g in recs[:len(d['rows']) // W * W]:
        assert g['lb_a'] == g['a'] and g['lb_b'] == g['b'], g
        gl, sl, sab, ds, ab, h, l05, lab, blab, llh, s = (D.dbl(g['lb_' + k]) for k in ('gl', 'sl', 'sab', 'ds', 'ab', 'h', 'l05', 'lab', 'blab', 'llh', 's'))
        b = D.dbl(g['b']); lnbeta = D.dbl(g['lnbeta']); assert s == lnbeta
        s1 = st(gl + ds); s2 = st(s1 + l05); s3 = st(s2 + b); s4 = st(s3 - blab); s5 = st(s4 - llh); assert s5 == s, (s5, s)
        F = R[i]['F']
        F['lb r1'] = float((s1 - (gl + ds)) * T); F['lb r2'] = float((s2 - (s1 + l05)) * T); F['lb r3'] = float((s3 - (s2 + b)) * T)
        F['lb r4'] = float((s4 - (s3 - blab)) * T); F['lb r5'] = float((s5 - (s4 - llh)) * T)
        F['lb blab'] = float((blab - b * lab) * T); F['lb ds'] = float((ds - (sl - sab)) * T)
        alt = gl + ds + l05 + b - blab - llh
        F['lb all sums ext'] = float(-(alt - lnbeta) * T)
        i += 1
print(i, len(R)); json.dump(R, open('feats2.json', 'w'))
