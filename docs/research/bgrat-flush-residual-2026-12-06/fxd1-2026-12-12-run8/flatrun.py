import json, struct, subprocess, sys
P = sys.argv[1]
raw = json.load(open('/home/koderbot/codex-runs/fxd1/w3/raw.json'))
inp = ''.join('BETADIST\t%s\n' % json.dumps(['0x' + r['x'], '0x' + r['g']['a'] if not r['g']['a'].startswith('0x') else r['g']['a'], '0x' + r['g']['b'] if not r['g']['b'].startswith('0x') else r['g']['b']]) for r in raw)
out = subprocess.run([P], input=inp, capture_output=True, text=True).stdout.split('\n')
agree = sum(o.strip()[2:] == r['xl'] for o, r in zip(out, raw))
print('flat-top answers equal to Excel: %d of %d' % (agree, len(raw)))
print(out[:2], raw[0]['xl'])
