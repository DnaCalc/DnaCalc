"""Ask Excel BETADIST for a gen.py selection; write xl answers into the json (field 'xl'). usage: ask.py SEL.json [chunk]"""
import sys, json, struct, time
sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/w')
import xl
def fh(h): return struct.unpack('>d', bytes.fromhex(h[2:]))[0]
fn = sys.argv[1]; chunk = int(sys.argv[2]) if len(sys.argv) > 2 else 2000
S = json.load(open(fn))
todo = [i for i, r in enumerate(S) if 'xl' not in r]
for s in range(0, len(todo), chunk):
    part = todo[s:s + chunk]; t = time.time()
    ans = xl.ask('BETADIST', [[fh(S[i]['x']), fh(S[i]['a']), fh(S[i]['b'])] for i in part], timeout=900)
    for i, v in zip(part, ans):
        S[i]['xl'] = ('0x%016x' % struct.unpack('<Q', struct.pack('<d', v))[0]) if isinstance(v, float) else str(v)
    json.dump(S, open(fn, 'w')); print('asked', s + len(part), 'of', len(todo), '%.1fs' % (time.time() - t), flush=True)
