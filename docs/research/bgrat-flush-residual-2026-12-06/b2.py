import ts, eng, random, json, math, hashlib, time
random.seed(4242)
rows = []
for i in range(200000):
    a = math.exp(random.uniform(math.log(0.6), math.log(3000)))
    b = math.exp(random.uniform(math.log(1e-5), math.log(0.2499)))
    x = random.uniform(0.55, 0.9995)
    rows.append((x, a, b, True))
t = time.time()
e0 = eng.eng("BETA.DIST", rows, env={'FBL5_V': '0'})
e1 = eng.eng("BETA.DIST", rows, env={'FBL5_V': '1'})
print('engine secs', time.time() - t)
diff = [(r, p, q) for r, p, q in zip(rows, e0, e1) if p != q]
print('rows where V0 != V1:', len(diff), 'of', len(rows))
frozen = [[ts.h(v) for v in r[:3]] + [p, q] for r, p, q in diff]
blob = json.dumps(frozen).encode()
print('frozen sha256', hashlib.sha256(blob).hexdigest()[:16])
open('b2-frozen.json', 'wb').write(blob)
