import sys, json, struct, subprocess; sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/w7'); sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/w')
import xl
from hyp import L
def hx(x): return '0x%016x' % struct.unpack('<Q', struct.pack('<d', x))[0]
P = '/home/koderbot/projects/DnaCalc/DnaCalc-lb1/target/fxprobe-soft/debug/fxprobe'
for fn, args, leaf in [('LN', [float(d['nu']) for d in L], 'lnnu'), ('LN', [float(-d['lnx']) for d in L], 'lnbase'), ('GAMMALN', [float(d['b']) for d in L], 'lb_gl'),
                       ('LN', [float(d['x']) for d in L], 'lnx'), ('LN', [float(d['a'] + d['b']) for d in L], 'lb_lab')]:
    ans = xl.ask(fn, [[v] for v in args], timeout=900)
    xh = [hx(v) for v in ans]
    eng = subprocess.run([P], input=''.join('%s\t%s\n' % (fn, json.dumps([hx(v)])) for v in args), capture_output=True, text=True).stdout.split('\n')[:len(args)]
    lv = [hx(float(d[leaf])) for d in L]
    print('%s(%s): Excel == engine public %d, Excel == bgrat leaf %d of %d' % (fn, leaf, sum(a == b for a, b in zip(xh, eng)), sum(a == b for a, b in zip(xh, lv)), len(args)))
