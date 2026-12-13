"""Re-simulate BETA.INV's Newton loop (beta_newton_lower) in Python against the engine's BETA.DIST (soft-AMD probe),
with switches on the correction's staging. usage: nsim.py MODE [N]"""
import sys, json, struct, subprocess, math, pickle, random
P = '/home/koderbot/projects/DnaCalc/DnaCalc-lb1/target/fxprobe-soft/debug/fxprobe4'
proc = subprocess.Popen([P], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, bufsize=1)
def hx(v): return '0x%016x' % struct.unpack('<Q', struct.pack('<d', v))[0]
def fh(h): return struct.unpack('<d', struct.pack('<Q', int(h, 16)))[0]
cache = {}
def bd(x, a, b, cum):
    k = (x, a, b, cum)
    if k in cache: return cache[k]
    proc.stdin.write('BETA.DIST\t%s\n' % json.dumps([hx(x), hx(a), hx(b), cum])); proc.stdin.flush()
    r = proc.stdout.readline().strip()
    v = fh(r) if r.startswith('0x') else None
    cache[k] = v; return v
def flush(v): return 0.0 if v != 0 and abs(v) < 2.2250738585072014e-308 else v
def nudge(v, k):
    if k == 0 or v == 0 or not math.isfinite(v): return v
    i = struct.unpack('<q', struct.pack('<d', v))[0] + k
    return struct.unpack('<d', struct.pack('<q', i))[0]
def newton(p, a, b, x0, mode, rnd):
    exponent = max(-13.0 - 5.0 / (a * a) - p ** -0.2, -150.0)
    tol = min(10.0 ** exponent, 2.220446049250313e-16)
    x = x0; iters = 0; last_corr = 0.0; last_adj = 1.0; step_limit = math.inf; best = x; be = math.inf; trials = 0
    while True:
        cdf = bd(x, a, b, True); dens = bd(x, a, b, False)
        if cdf is None or dens is None: return 'error:Num'
        if b != 1.0: cdf = flush(cdf)
        df = flush(cdf - p); e = abs(df)
        if e < be: be = e; best = x
        if iters >= 500: return best if be <= 1e-12 * p else 'error:Num'
        if e == 0: return best
        if mode == 'dens1': dens = nudge(dens, rnd.choice((-1, 0, 1)))
        corr = df / dens if dens else math.inf
        if not math.isfinite(corr) or abs(corr) <= tol: return best
        if last_corr != 0 and corr * last_corr <= 0: step_limit = max(abs(last_adj), 1e-300)
        last_corr = corr; factor = 1.0
        while True:
            trials += 1
            if trials >= 700: return best if be <= 1e-12 * p else 'error:Num'
            scaled = flush(factor * df)
            if scaled == 0: return best
            last_adj = scaled / dens
            nxt = x - last_adj
            if abs(last_adj) < step_limit and 0 < nxt < 1:
                if nxt == x:
                    return best if (factor == 1.0 or b == 1.0 or x >= 1 - 2.220446049250313e-16 or be <= 1e-3 * p) else 'error:Num'
                x = nxt; iters += 1; break
            factor = factor / 3.0
if __name__ == '__main__':
    mode = sys.argv[1]; N = int(sys.argv[2]) if len(sys.argv) > 2 else 10 ** 9
    R = pickle.load(open('/tmp/fxd1_rep2.pkl', 'rb'))
    R = [r for r in R if r['tr']][:N]
    rnd = random.Random(7)
    same = ok = base = 0
    for r in R:
        p, a, b = [fh(v) for v in r['args']]
        if p > 0.5: continue
        x0 = r['tr'][0][1]
        got = newton(p, a, b, x0, mode, rnd)
        g = hx(got) if isinstance(got, float) else got
        same += g == r['mine']; ok += g == r['exp']; base += r['mine'] == r['exp']
    print(mode, 'rows', len(R), 'sim == engine', same, 'sim == excel', ok, 'engine == excel', base)
