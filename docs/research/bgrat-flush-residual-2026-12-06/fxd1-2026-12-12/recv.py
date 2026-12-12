import sys, os, subprocess, json
sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/w')
from ld import rows
from rp import norm_arg
PROBE = '/home/koderbot/projects/DnaCalc/DnaCalc-lb1/target/fxprobe-dbg/debug/fxprobe'
def run(fn, R, v):
    inp = ''.join('%s\t%s\n' % (fn, json.dumps([norm_arg(x) for x in r['args']])) for r in R)
    env = dict(os.environ); [env.pop(k, None) for k in ('FXD1_DBG', 'FXD1_T', 'FXD1_OLD')]; env['FXD1_V'] = v
    return subprocess.run([PROBE], input=inp, capture_output=True, text=True, env=env).stdout.split('\n')[:len(R)]
v0, v1 = sys.argv[1], sys.argv[2]
for fn in ('BETADIST', 'BETA.DIST', 'T.DIST.2T'):
    R = rows(fn); o, n = run(fn, R, v0), run(fn, R, v1)
    print('%-10s %s match %d, %s match %d of %d (gained %d lost %d)' % (fn, v0 or '-', sum(a == r['expected'] for a, r in zip(o, R)), v1, sum(a == r['expected'] for a, r in zip(n, R)), len(R),
          sum(a != r['expected'] and b == r['expected'] for a, b, r in zip(o, n, R)), sum(a == r['expected'] and b != r['expected'] for a, b, r in zip(o, n, R))))
