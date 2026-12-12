import sys, json, struct, time; sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/w')
import xl
def fh(h): return struct.unpack('>d', bytes.fromhex(h[2:]))[0]
def hx(v): return ('0x%016x' % struct.unpack('<Q', struct.pack('<d', v))[0]) if isinstance(v, float) else str(v)
R = json.load(open('/tmp/leaves.json'))
out = {}
try: out = json.load(open('bd_ans.json'))
except FileNotFoundError: pass
todo = [i for i in range(len(R)) if str(i) not in out]
B = int(sys.argv[1]) if len(sys.argv) > 1 else 500
t0 = time.time()
for s in range(0, len(todo), B):
    part = todo[s:s + B]
    ans = xl.ask('BETA.DIST', [[fh(R[i]['x']), fh(R[i]['a']), fh(R[i]['b']), True] for i in part], timeout=600)
    for i, v in zip(part, ans): out[str(i)] = hx(v)
    json.dump(out, open('bd_ans.json', 'w')); print('asked', len(out), '%.0fs' % (time.time() - t0), flush=True)
same = sum(out[str(i)] == R[i]['xl'] for i in range(len(R)) if str(i) in out)
print('BETA.DIST == BETADIST', same, 'of', len(out))
