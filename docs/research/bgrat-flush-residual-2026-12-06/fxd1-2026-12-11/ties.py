"""For bgrat tail ties (BETADIST, BETA.DIST rows): which rule picks Excel's neighbour?"""
import sys, json, struct, subprocess, collections
sys.path.insert(0, '/home/koderbot/codex-runs/fbl5/pylib'); sys.path.insert(0, '.'); sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/w')
from fractions import Fraction as Fr
import dbg as D
from ld import rows
from rp import norm_arg
def f(h): return struct.unpack('>d', bytes.fromhex(h))[0]
def ulp(x):
    m, e = __import__('math').frexp(abs(x)); return Fr(2) ** (e - 53)
C = collections.Counter(); out = []
for fn in sys.argv[1:]:
    R = rows(fn)
    inp = ''.join('%s\t%s\nABS\t["0x3ff0000000000000"]\n' % (fn, json.dumps([norm_arg(a) for a in r['args']])) for r in R)
    p = subprocess.run([D.PROBE], input=inp, capture_output=True, text=True, env={'FXD1_DBG': '1'})
    so = p.stdout.split('\n')
    # align: split stderr by ABS calls is impossible; rerun singly
    for r in R:
        inp = '%s\t%s\n' % (fn, json.dumps([norm_arg(a) for a in r['args']]))
        p = subprocess.run([D.PROBE], input=inp, capture_output=True, text=True, env={'FXD1_DBG': '1'})
        g = {}
        for l in p.stderr.split('\n'):
            if l.startswith('BGQ '): g.update(dict(kv.split('=') for kv in l[4:].split()))
            if l.startswith('BG '): g.update(dict(kv.split('=') for kv in l[3:].split()))
        ours = p.stdout.strip(); xl = r['expected']
        if not g or not xl.startswith('0x') or not ours.startswith('0x'): C['other'] += 1; continue
        q = Fr(f(g['q'])); w = Fr(f(g['w'])); corr = D.ext(g['corr']); cs = Fr(float(corr))
        if abs(cs) < Fr(2) ** -1022: C['flush'] += 1; continue
        tail = q + cs; st = Fr(float(tail)); u = ulp(float(tail)); pos = (tail - st) / u
        X = Fr(f(xl[2:])); O = Fr(f(ours[2:]))
        if w != 0: C['seeded'] += 1; continue
        if abs(abs(pos) - Fr(1, 2)) > Fr(1, 100): C['not tie'] += 1; continue
        up = X > O  # Excel took the larger neighbour
        resid = corr - cs  # unstored correction bits
        key = ('exact' if abs(pos) == Fr(1, 2) else 'near', 'xl-up' if up else 'xl-down', 'resid+' if resid > 0 else ('resid-' if resid < 0 else 'resid0'), 'b=.5' if r['args'][2] in ('0x3fe0000000000000',) else 'b')
        C[key] += 1
for k, v in sorted(C.items(), key=str): print(k, v)
