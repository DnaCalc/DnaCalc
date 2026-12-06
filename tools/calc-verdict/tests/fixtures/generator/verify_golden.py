"""verify_golden.py: read golden.json and golden-mix.json back and check them through at(i) in a fresh process
(lane fsf2). This is the shape of milestone 1's golden-vector test: ids and canonical text, lengths, the vectors,
and the SHA-256 of chunk 0's argument lines, here recomputed by at(i) where golden.py used plain loops."""
import glob, json, hashlib
from gen2 import *

g = json.load(open("golden.json")); bad = 0; nvec = 0; cache = {}
for r in g["batches"]:
    if r["file"] not in cache: cache[r["file"]] = {b.name: b for b in load(r["file"])}
    b = cache[r["file"]][r["name"]]
    ok = (b.batch_id, b.text_id, len(b), b.canonical) == (r["batch_id"], r["text_id"], r["len"], r["canonical"])
    ok &= [x["run_id"] for x in r["calls"]] == b.run_ids
    for v in r["vectors"]:
        ok &= [b.args(v["index"], c) for c in range(len(b.calls))] == v["args"]; nvec += 1
    h = hashlib.sha256()
    for i in range(r["chunk0_rows"]): h.update((",".join(b.args(i)) + "\n").encode())
    ok &= h.hexdigest() == r["chunk0_args_sha256"]
    bad += not ok
    if not ok: print("MISMATCH", r["name"])
m = json.load(open("golden-mix.json"))
for s in m["streams"]:
    k = key_of(s["batch"], s["axis"], s["seed"])
    ok = hashlib.sha256(s["key_text_utf8"].encode()).hexdigest()[:16] == s["key"] == f"{k:016x}"
    ok &= all(f"{mix(k, x['i']):016x}" == x["u"] for x in s["mix"])
    bad += not ok
for case in m["wide_integer_inputs"]:
    batch, = parse(case["source"])
    bad += batch.length() != case["length"] or not all(batch.args(row["i"]) == [row["arg"]] for row in case["vectors"])
print(f"{len(g['batches'])} batches, {nvec} vectors, {sum(r['chunk0_rows'] for r in g['batches']):,d} chunk-0 rows rehashed by at(i), "
      f"{sum(len(s['mix']) for s in m['streams'])} mix outputs, {sum(len(c['vectors']) for c in m['wide_integer_inputs'])} wide-integer vectors; failures: {bad}")

expected = {(f, b.name) for f in glob.glob("recipes/*.gen") for b in load(f)}
actual = [(r["file"], r["name"]) for r in g["batches"]]
assert len(actual) == len(expected) == 39 and set(actual) == expected
raise SystemExit(bool(bad))
