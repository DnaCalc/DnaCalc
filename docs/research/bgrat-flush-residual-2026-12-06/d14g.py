"""Design C: groups of flush-edge runs sharing exactly the same stored z (different x and nu). BETADIST."""
import ts, eng, random, json, math, struct, time, sys
sys.path.insert(0, "/home/koderbot/codex-runs/fbl5/pylib")
from fractions import Fraction as Fr
random.seed(int(sys.argv[1])); NG = int(sys.argv[2]); PER = int(sys.argv[3]); OUT = sys.argv[4]
def nxt(x, k):
    return struct.unpack('>d', struct.pack('>q', struct.unpack('>q', struct.pack('>d', x))[0] + k))[0]
def rn(fr, bits):
    s = 1 if fr > 0 else -1; v = abs(fr)
    e = v.numerator.bit_length() - v.denominator.bit_length()
    if Fr(2) ** e > v: e -= 1
    scale = Fr(2) ** (bits - 1 - e); m = v * scale
    fl = m.numerator // m.denominator; rem = m - fl
    if rem > Fr(1, 2) or (rem == Fr(1, 2) and fl % 2 == 1): fl += 1
    return s * Fr(fl) / scale
def x87mul(a, b): return float(rn(rn(Fr(a) * Fr(b), 64), 53))
cand = []
for gi in range(NG):
    zt = random.uniform(686.0, 703.0)
    xs = []; 
    for j in range(PER * 3):
        nu = math.exp(random.uniform(math.log(2000), math.log(40000)))
        xs.append(math.exp(-zt / nu))
    L = [ts.f(v) for v in eng.eng("LN", [(x,) for x in xs])]
    got = 0
    for x, l in zip(xs, L):
        nu0 = -zt / l
        for k in (0, 1, -1, 2, -2, 3, -3, 4, -4):
            nu = nxt(nu0, k)
            if x87mul(-nu, l) == zt:
                cand.append([x, nu, nu + 0.25, gi, zt]); got += 1; break
        if got >= PER: break
print('candidates', len(cand)); sys.stdout.flush()
def edge_for(pairs):
    grid = [0.012 * 1.2 ** i for i in range(25)]; G = len(grid)
    en = eng.eng("BETA.DIST", [(x, a, b, True) for (x, a) in pairs for b in grid])
    edges = []
    for i, (x, a) in enumerate(pairs):
        pat = [en[i * G + j] != '0000000000000000' for j in range(G)]
        e = None
        for j in range(G - 1):
            if pat[j] != pat[j + 1]:
                e = [x, a, grid[j], grid[j + 1], pat[j]]; break
        edges.append(e)
    live = [e for e in edges if e]
    for it in range(60):
        mids = [(e[2] + e[3]) / 2 for e in live]
        res = eng.eng("BETA.DIST", [(e[0], e[1], m, True) for e, m in zip(live, mids)])
        done = True
        for e, m, r in zip(live, mids, res):
            if m == e[2] or m == e[3]: continue
            done = False
            if (r != '0000000000000000') == e[4]: e[2] = m
            else: e[3] = m
        if done: break
    return edges
pairs = [(c[0], c[2]) for c in cand]
for rnd in range(4):
    edges = edge_for(pairs)
    for c, e in zip(cand, edges):
        if e is not None: c[2] = float(Fr(c[1]) + Fr(1, 2) - Fr(e[2]) / 2)
    pairs = [(c[0], c[2]) for c in cand]
edges = edge_for(pairs)
K = 12; runs = []
for c, e in zip(cand, edges):
    if e is None: continue
    bs = [nxt(e[2], k) for k in range(-K, K + 1)]
    if any(float(Fr(e[1]) + (Fr(b) - 1) / 2) != c[1] for b in bs): continue
    runs.append((e + [c[3], c[4]], bs))
rows = [(e[0], e[1], b) for e, bs in runs for b in bs]
import time
xl = []
FN = sys.argv[5] if len(sys.argv) > 5 else "BETADIST"
for i in range(0, len(rows), 250):
    t0 = time.time()
    part = rows[i:i + 250] if FN == "BETADIST" else [r + (True,) for r in rows[i:i + 250]]
    try:
        xl += ts.ask(FN, part)
    except Exception as err:
        print('STOPPED at row', i, str(err)[:160]); break
    dt = time.time() - t0
    if dt > 40:
        print('STOPPED: slow batch at row', i, '%.0f s' % dt); break
rows = rows[:len(xl)]
runs = runs[:len(xl) // (2 * K + 1)]
rows = rows[:len(runs) * (2 * K + 1)]; xl = xl[:len(rows)]
print('runs', len(runs), 'rows', len(rows))
json.dump({'rows': [[ts.h(v) for v in r[:3]] for r in rows], 'xl': xl, 'edges': [e for e, bs in runs], 'K': K}, open(OUT, 'w'))
