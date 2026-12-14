import pickle, struct, math
def fh(h): return struct.unpack('>d', bytes.fromhex(h[2:]))[0]
def hx(v): return '0x%016x' % struct.unpack('<Q', struct.pack('<d', v))[0]
def bits(v): return struct.unpack('<q', struct.pack('<d', v))[0]
R = pickle.load(open('/tmp/fxd1_rep2.pkl', 'rb'))
rows = []
for r in R:
    tr = r['tr']
    if not tr: continue
    reps = [k for k in range(1, len(tr)) if tr[k][5] == tr[k-1][5]]
    if not reps: continue
    k = reps[0]
    best = None; be = None
    for t in tr[:k]:
        if be is None or abs(t[2]) < be: be = abs(t[2]); best = t[1]
    stop_ans = hx(best)
    if r['mine'] == r['exp'] and stop_ans == r['exp']: continue   # repeat does not matter
    group = 'STOP' if stop_ans == r['exp'] else ('RUN' if r['mine'] == r['exp'] else 'OTHER')
    p, a, b = [fh(v) for v in r['args']]
    signs = sum(1 for i in range(1, k + 1) if tr[i][3] * tr[i-1][3] < 0)
    lastsc = max([i for i in range(1, k + 1) if tr[i][3] * tr[i-1][3] < 0] or [0])
    t, t0 = tr[k], tr[k-1]
    u = math.ulp(t0[1])
    damped = (t[6] - t0[6]) > 1
    dx = bits(t[1]) - bits(t0[1])
    pdx = bits(t0[1]) - bits(tr[k-2][1]) if k >= 2 else 0
    rows.append((group, p, a, b, k, len(tr), signs, k - lastsc, t0[3] / u, dx, pdx, damped, t[6], abs(t[2]) == be))
rows.sort()
print('group    p          a        b      k   n  signs since  corr/ulp   dx    pdx damped trials repeatIsBest')
for g in rows: print('%-5s %9.3g %8.4g %8.4g %4d %4d %4d %4d %9.3f %6d %6d %5s %5d %s' % g)
