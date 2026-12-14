import sys, json; sys.path.insert(0, '.')
import dbg as D
allr = []
for fn in ['f2.json', 'f4.json', 'f5.json']:
    d = json.load(open('/home/koderbot/codex-runs/fbl5/w/' + fn)); W = 2 * d['K'] + 1
    out, recs = D.run(d['rows'])
    for r in range(len(d['rows']) // W):
        for k in range(W):
            i = r * W + k; allr.append({'run': fn + ':%d' % r, 'xl': d['xl'][i], 'g': recs[i], 'x': d['rows'][i][0]})
json.dump(allr, open('raw.json', 'w')); print(len(allr))
