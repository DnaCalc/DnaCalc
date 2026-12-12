import sys, pickle, struct, math
sys.argv = ['x', 'BETA.INV,BETAINV']
R = pickle.load(open('/tmp/fxd1_binv_BETA.INV_BETAINV.pkl', 'rb'))
def fh(h): return struct.unpack('>d', bytes.fromhex(h[2:]))[0]
def hx(v): return '0x%016x' % struct.unpack('<Q', struct.pack('<d', v))[0]
def unit(r):
    a = r['args']; return len(a) == 3 or (len(a) == 5 and fh(a[3]) == 0.0 and fh(a[4]) == 1.0)
U = [r for r in R if unit(r) and r['tr'] and r['exp'].startswith('0x')]
def ans(r, K):
    for (it, x, df, corr, best, cdf, trials) in r['tr']:
        if abs(corr) <= K: return hx(best)
    return r['mine']
for e in range(-160, -99, 2):
    K = 10.0 ** e
    got = [ans(r, K) == r['exp'] for r in U]
    gain = [r for r, g in zip(U, got) if g and r['mine'] != r['exp']]; loss = [r for r, g in zip(U, got) if not g and r['mine'] == r['exp']]
    print('K 1e%d  matched %d (+%d / -%d)' % (e, sum(got), len(gain), len(loss)), ' '.join('%.2g' % fh(r['args'][0]) for r in loss[:6]))
