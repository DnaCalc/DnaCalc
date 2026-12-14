import sys, json, struct, collections; sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/w7')
import numpy as np, eng
from fractions import Fraction as Fr
U = Fr(2) ** -1074; THR = Fr(2) ** -1022 - U / 2
raw = json.load(open('/home/koderbot/codex-runs/fxd1/w3/raw.json'))
def fh(h): return struct.unpack('>d', bytes.fromhex(h))[0]
rows = [(fh(r['x']), fh(r['g']['a']), fh(r['g']['b'])) for r in raw]
recs = eng.run(rows)
runs = collections.defaultdict(list)
for i, r in enumerate(raw): runs[r['run']].append(i)
m = [float((abs(eng.ext(g['corr'])) - THR) / U) for g in recs]
gaps = []; agree = 0
for k, idx in runs.items():
    nz = [m[i] for i in idx if raw[i]['xl'] != '0000000000000000']; zz = [m[i] for i in idx if raw[i]['xl'] == '0000000000000000']
    gaps.append(min(-x for x in zz) - max(-x for x in nz))
agree = sum(rec['res'][2:] == r['xl'] for rec, r in zip(recs, raw))
g = np.array(gaps); print('flat-top new: consistent %d/25 mean gap %+.3f min %+.2f; answers equal to Excel %d of %d' % ((g > 0).sum(), g.mean(), g.min(), agree, len(raw)))
