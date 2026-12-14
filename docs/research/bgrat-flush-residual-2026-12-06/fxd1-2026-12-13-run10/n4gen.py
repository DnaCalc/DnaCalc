"""dc-n4jwx designed rows: BETA.INV(p, a, b) with p in [1e-300, 1e-235], a, b in (1.05, 200), each with a first CDF repeat
on our path whose stop (best before the repeat) would change the answer. usage: n4gen.py SEED COUNT OUT.json"""
import sys, json, random, struct, subprocess, math
T = '/home/koderbot/projects/DnaCalc/DnaCalc-lb1/target/fxprobe-t/debug/fxprobet'
def hx(v): return '0x%016x' % struct.unpack('<Q', struct.pack('<d', v))[0]
def fh(h): return struct.unpack('>d', bytes.fromhex(h[2:]))[0]
seed, count, out = int(sys.argv[1]), int(sys.argv[2]), sys.argv[3]
rnd = random.Random(seed); keep = []
while len(keep) < count:
    cand = []
    for _ in range(400):
        p = 10 ** rnd.uniform(-300, -235); a = math.exp(rnd.uniform(math.log(1.05), math.log(200))); b = math.exp(rnd.uniform(math.log(1.05), math.log(200)))
        cand.append([hx(p), hx(a), hx(b)])
    inp = ''.join('BETA.INV\t%s\n' % json.dumps(c) for c in cand)
    pr = subprocess.run([T], input=inp, capture_output=True, text=True, env={'FXD1_DBG': '1', 'BETA_TRACE': '1'})
    cur = []; k = 0
    for l in pr.stderr.split('\n'):
        if l.startswith('it '):
            t = l.split(); cur.append((fh('0x' + t[3]), fh('0x' + t[7]), fh('0x' + t[5])))
        elif l.startswith('ROW '):
            c = cand[k]; k += 1; ans = l[4:].strip(); tr = cur; cur = []
            if not ans.startswith('0x') or not tr: continue
            reps = [i for i in range(1, len(tr)) if tr[i][2] == tr[i - 1][2]]
            if not reps: continue
            j = reps[0]; best = None; be = None
            for x, df, cdf in tr[:j]:
                if be is None or abs(df) < be: be = abs(df); best = x
            if hx(best) != ans:
                keep.append({'args': c, 'ours': ans, 'stop_at_first_repeat': hx(best), 'first_repeat': j, 'n': len(tr)})
    print('kept', len(keep), flush=True)
json.dump(keep[:count], open(out, 'w'))
