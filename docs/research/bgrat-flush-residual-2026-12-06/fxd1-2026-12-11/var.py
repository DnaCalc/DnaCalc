"""Score hook variants (BGV lines) on the flat-top runs."""
import sys, json, subprocess, collections
sys.path.insert(0, '.')
from fractions import Fraction as Fr
import dbg as D
U = Fr(2) ** -1074; THR = Fr(2) ** -1022 - U / 2
recs = []; xl = []; run = []
for fn in ['f2.json', 'f4.json', 'f5.json']:
    d = json.load(open('/home/koderbot/codex-runs/fbl5/w/' + fn)); W = 2 * d['K'] + 1
    rows = d['rows'][:len(d['rows']) // W * W]
    inp = ''.join('BETADIST\t%s\n' % json.dumps(['0x' + c for c in r[:3]]) for r in rows)
    p = subprocess.run([D.PROBE], input=inp, capture_output=True, text=True, env={'FXD1_DBG': '1'})
    cur = {}
    for l in p.stderr.split('\n'):
        if l.startswith('BGV '): cur = dict(kv.split('=') for kv in l[4:].split())
        elif l.startswith('BG '): cur.update(dict(kv.split('=') for kv in l[3:].split())); recs.append(cur); cur = {}
    xl += d['xl'][:len(rows)]; run += ['%s:%d' % (fn, i // W) for i in range(len(rows))]
runs = collections.defaultdict(list)
for i, k in enumerate(run): runs[k].append(i)
def score(key):
    m = [float((abs(D.ext(g[key])) - THR) / U) for g in recs]
    gaps = []
    for k, idx in runs.items():
        nz = [m[i] for i in idx if xl[i] != '0000000000000000']; zz = [m[i] for i in idx if xl[i] == '0000000000000000']
        gaps.append(min(-x for x in zz) - max(-x for x in nz))
    print('%-5s consistent %2d/%d mean gap %+.3f min %+.3f' % (key, sum(g > 0 for g in gaps), len(gaps), sum(gaps) / len(gaps), min(gaps)))
for k in ('corr', 'v1', 'v2', 'v3', 'v4', 'v5', 'v6'): score(k)
