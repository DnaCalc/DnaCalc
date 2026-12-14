"""Score a correction program on fbl5's 25 flat-top runs (raw.json leaves): per-run consistency gap."""
import sys, json, struct, collections
sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/w7'); sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/w3')
import numpy as np
from fractions import Fraction as Fr
import dbg as D
from hyp import EXP, rn53, rn64
U = Fr(2) ** -1074; THR = Fr(2) ** -1022 - U / 2
raw = json.load(open('/home/koderbot/codex-runs/fxd1/w3/raw.json'))
def fd(h): return Fr(struct.unpack('>d', bytes.fromhex(h))[0])
FL = []
for r in raw:
    g = r['g']; d = {k: fd(g[k]) for k in ('a', 'b', 'nu', 'lnx', 'z', 'power', 'lnbase', 'logpower', 'lnnu', 'lnbeta', 'num')}
    d['sno_x'] = D.ext(g['sno']); d['corr_x'] = D.ext(g['corr']); d['nz'] = r['xl'] != '0000000000000000'; d['run'] = r['run']
    FL.append(d)
runs = collections.defaultdict(list)
for i, d in enumerate(FL): runs[d['run']].append(i)
def flat(fn, label):
    m = [float((abs(fn(d)) - THR) / U) for d in FL]
    gaps = []
    for k, idx in runs.items():
        nz = [m[i] for i in idx if FL[i]['nz']]; zz = [m[i] for i in idx if not FL[i]['nz']]
        lo = max(-x for x in nz) if nz else -1e9; hi = min(-x for x in zz) if zz else 1e9
        gaps.append(hi - lo)
    g = np.array(gaps); print('%-55s flat-top consistent %2d/25 mean gap %+.3f min %+.2f' % (label, (g > 0).sum(), g.mean(), g.min()), flush=True)
    return g
