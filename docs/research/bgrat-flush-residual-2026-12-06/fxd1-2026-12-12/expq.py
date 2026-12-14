import sys, json, struct, subprocess; sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/w7'); sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/w')
import xl
from hyp import L
from x87 import comp
def hx(x): return '0x%016x' % struct.unpack('<Q', struct.pack('<d', x))[0]
args = []
for d in L:
    s, drops = comp(-d['z'], [d['lnnu'], d['lnbeta']])
    args += [float(s), float(drops[0]), float(drops[1])]
args = [a + 0.0 for a in args]
P = '/home/koderbot/projects/DnaCalc/DnaCalc-lb1/target/fxprobe-soft/debug/fxprobe'
eng = subprocess.run([P], input=''.join('EXP\t%s\n' % json.dumps([hx(a)]) for a in args), capture_output=True, text=True).stdout.split('\n')[:len(args)]
nz = [i for i, a in enumerate(args) if a != 0.0]
ans = xl.ask('EXP', [[args[i]] for i in nz], timeout=900)
xlh = {i: hx(v) if isinstance(v, float) else str(v) for i, v in zip(nz, ans)}
diff = [i for i in nz if xlh[i] != eng[i]]
print('EXP asked', len(nz), 'differ', len(diff))
for i in diff[:10]: print('  arg', args[i], 'xl', xlh[i], 'eng', eng[i], 'kind', ['s', 'd1', 'd2'][i % 3])
