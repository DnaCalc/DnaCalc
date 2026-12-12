import sys, json, os, subprocess
PROBE = '/home/koderbot/projects/DnaCalc/DnaCalc-lb1/target/fxprobe-dbg/debug/fxprobe'
R = json.load(open(sys.argv[3] if len(sys.argv) > 3 else '/tmp/leaves.json'))
inp = ''.join('BETADIST\t%s\n' % json.dumps([r['x'], r['a'], r['b']]) for r in R)
def run(v):
    env = dict(os.environ); [env.pop(k, None) for k in ('FXD1_DBG', 'FXD1_T', 'FXD1_OLD')]; env['FXD1_V'] = v
    return subprocess.run([PROBE], input=inp, capture_output=True, text=True, env=env).stdout.split('\n')[:len(R)]
A, B = run(sys.argv[1]), run(sys.argv[2])
g = sum(a != r['xl'] and b == r['xl'] for a, b, r in zip(A, B, R)); l = sum(a == r['xl'] and b != r['xl'] for a, b, r in zip(A, B, R))
print('%s -> %s: changed %d, gained %d, lost %d' % (sys.argv[1] or '-', sys.argv[2], sum(a != b for a, b in zip(A, B)), g, l))
