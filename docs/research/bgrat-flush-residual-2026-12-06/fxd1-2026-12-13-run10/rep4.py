import pickle, struct, collections, sys
def fh(h): return struct.unpack('>d', bytes.fromhex(h[2:]))[0]
def hx(v): return '0x%016x' % struct.unpack('<Q', struct.pack('<d', v))[0]
A = pickle.load(open('/tmp/fxd1_binv_BETA.INV_BETAINV.pkl', 'rb'))
def unit(r):
    a = r['args']; return len(a) == 3 or (len(a) == 5 and fh(a[3]) == 0.0 and fh(a[4]) == 1.0)
A = [r for r in A if unit(r) and r['tr'] and r['exp'].startswith('0x')]
B = pickle.load(open('/tmp/fxd1_rep2.pkl', 'rb'))
B = [r for r in B if r['tr'] and r['exp'].startswith('0x')]
def sim(r, ties, gate):
    best = None; be = None; prev = None
    for k, t in enumerate(r['tr']):
        it, x, df, corr, _, cdf, trials = t
        if prev is not None and cdf == prev and gate(r, k, t):
            return hx(best)
        e = abs(df)
        if be is None or e < be or (ties and e == be):
            be = e; best = x
        prev = cdf
    return hx(best)
def evaluate(rows, ties, gate, name):
    valid = [r for r in rows if sim(r, False, lambda *a: False) == r['mine']]
    got = [sim(r, ties, gate) == r['exp'] for r in valid]
    base = sum(r['mine'] == r['exp'] for r in valid)
    gain = sum(1 for r, g in zip(valid, got) if g and r['mine'] != r['exp']); loss = sum(1 for r, g in zip(valid, got) if not g and r['mine'] == r['exp'])
    return len(valid), len(rows), base, sum(got), gain, loss
never = lambda r, k, t: False
for ties in (False, True):
    for N in (None, 0, 30, 40, 45, 50, 60, 70, 75, 80):
        gate = never if N is None else (lambda r, k, t, N=N: t[0] >= N)
        ea = evaluate(A, ties, gate, 'bank'); eb = evaluate(B, ties, gate, 'fxo2')
        print('ties<= %-5s gate it>=%-4s bank valid %d/%d base %d got %d (+%d -%d) | fxo2 valid %d/%d base %d got %d (+%d -%d)' % ((ties, N) + ea + eb))
