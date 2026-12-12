import sys, json, struct; sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/w7'); sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/w')
import xl, subprocess
from hyp import L
def hx(x): return '0x%016x' % struct.unpack('<Q', struct.pack('<d', x))[0]
rows = [(float(-d['lnx']), float(d['power'])) for d in L]
ans = xl.ask('POWER', [[b, e] for b, e in rows], timeout=900)
P = '/home/koderbot/projects/DnaCalc/DnaCalc-lb1/target/fxprobe-soft/debug/fxprobe'
inp = ''.join('POWER\t%s\n' % json.dumps([hx(b), hx(e)]) for b, e in rows)
eng = subprocess.run([P], input=inp, capture_output=True, text=True).stdout.split('\n')[:len(rows)]
num = [hx(float(d['num'])) for d in L]
xlh = [hx(v) for v in ans]
print('Excel POWER == engine POWER', sum(a == b for a, b in zip(xlh, eng)), 'of', len(rows))
print('Excel POWER == bgrat num', sum(a == b for a, b in zip(xlh, num)))
print('engine POWER == bgrat num', sum(a == b for a, b in zip(eng, num)))
json.dump({'xl': xlh, 'eng': eng}, open('/tmp/powq.json', 'w'))
