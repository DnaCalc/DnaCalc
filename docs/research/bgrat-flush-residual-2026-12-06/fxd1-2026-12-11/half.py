"""b = 0.5 BETA.DIST misses: q (erfc) vs exact, correction, and where the tail sits."""
import sys, json, struct, subprocess
sys.path.insert(0, '/home/koderbot/codex-runs/fbl5/pylib'); sys.path.insert(0, '.'); sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/w')
import mpmath as mp
from fractions import Fraction as Fr
import dbg as D
from ld import rows
from rp import norm_arg
mp.mp.prec = 200
def f(h): return struct.unpack('>d', bytes.fromhex(h))[0]
def ulpof(x): return Fr(2) ** (int(mp.floor(mp.log(abs(mp.mpf(x)), 2))) - 52)
R = [r for r in rows('BETA.DIST') if r['args'][2] in ('0x3fe0000000000000',) or (isinstance(r['args'][2], float) and r['args'][2] == 0.5)]
print(len(R))
for r in R:
    args = [norm_arg(a) for a in r['args']]
    inp = 'BETA.DIST\t%s\n' % json.dumps(args)
    p = subprocess.run([D.PROBE], input=inp, capture_output=True, text=True, env={'FXD1_DBG': '1'})
    g = {}
    for l in p.stderr.split('\n'):
        if l.startswith('BGQ '): g.update(dict(kv.split('=') for kv in l[4:].split()))
        if l.startswith('BG '): g.update(dict(kv.split('=') for kv in l[3:].split()))
    if not g: print('no bgrat', args); continue
    q = Fr(f(g['q'])); z = f(g['z']); corr = D.ext(g['corr']); cs = Fr(float(corr))
    Q = mp.erfc(mp.sqrt(mp.mpf(z)))
    qerr = float((mp.mpf(q.numerator) / q.denominator - Q) / (Q * mp.mpf(2) ** -52))
    tail = q + cs; u = ulpof(float(tail)); pos = float((tail - Fr(float(tail))) / u)
    out = p.stdout.strip(); xl = r['expected']
    print('x %.6f a %-6s z %.4f  q-Q %+.3f ulp(q)  corr/q %.2e  tail frac-from-stored %+.4f  ours %s xl %s' % (f(args[0][2:]), f(args[1][2:]), z, qerr, float(cs / q), pos, out[-4:], xl[-4:]))
