import sys, json, os, subprocess
PROBE = '/home/koderbot/projects/DnaCalc/DnaCalc-lb1/target/fxprobe-dbg/debug/fxprobe'
R = json.load(open('/tmp/leaves.json'))
inp = ''.join('BETADIST\t%s\n' % json.dumps([r['x'], r['a'], r['b']]) for r in R)
for v in sys.argv[1:]:
    env = dict(os.environ); [env.pop(k, None) for k in ('FXD1_DBG', 'FXD1_T', 'FXD1_OLD')]; env['FXD1_V'] = v
    out = subprocess.run([PROBE], input=inp, capture_output=True, text=True, env=env).stdout.split('\n')[:len(R)]
    print('variant %-6s' % (v or '-'), sum(o == r['xl'] for o, r in zip(out, R)), 'of', len(R), flush=True)
