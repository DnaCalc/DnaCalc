"""golden.py: write golden.json and golden-mix.json from the gen2.py model (lane fsf2), for milestone 1's Rust tests.
Per batch: ids, canonical text, length, argument tokens at about 12 indexes for every call, SHA-256 of the argument
lines of chunk 0 and of the whole batch (call 0), and for sampled batches the count of distinct invocations.
An argument line is the tokens of one invocation joined by "," and ended by LF. Token forms: a number is its 16
lower-case hex digits; TRUE, FALSE; text as t: and UTF-16 code units in hex; an error as written; blank.
Usage: python3 golden.py [processes]"""
import sys, json, glob, hashlib, time, multiprocessing
from gen2 import *

FILES = sorted(glob.glob("recipes/*.gen"))
CHUNK = 65536


def work(job):
    f, name = job; b = next(x for x in load(f) if x.name == name); n = len(b); t0 = time.time()
    picks = sorted({0, 1, n - 1, n // 2, min(n - 1, CHUNK - 1), min(n - 1, CHUNK)} | {mulhi(mix(key_of("golden", name, 0), j), n) for j in range(6)})
    h0, hall = hashlib.sha256(), hashlib.sha256(); seen = set(); sampled = any(isinstance(t, Sample) for t in b.terms)
    rows = b.space.seq() if isinstance(b.space, Product) else (b.at(i) for i in range(n))   # products by plain loops, the rest by at(i)
    for i, env in enumerate(rows):
        line = (",".join(b.args_of(env, 0, i)) + "\n").encode()
        if i < CHUNK: h0.update(line)
        hall.update(line)
        if sampled: seen.add(hashlib.blake2b(line, digest_size=16).digest())
    assert i == n - 1
    out = {"file": f, "name": name, "batch_id": b.batch_id, "text_id": b.text_id, "len": n, "claim": b.claim, "canonical": b.canonical,
           "calls": [{"function": fn, "run_id": rid, "canonical": c} for (fn, _), rid, c in zip(b.calls, b.run_ids, b.canon_calls)],
           "chunk0_rows": min(n, CHUNK), "chunk0_args_sha256": h0.hexdigest(), "all_args_sha256": hall.hexdigest(),
           "vectors": [{"index": i, "args": [b.args(i, c) for c in range(len(b.calls))]} for i in picks]}
    if sampled: out["distinct_invocations"] = len(seen)
    out["_seconds"] = round(time.time() - t0, 1)
    return out


def wide_integer_vectors():
    # Integer reductions use unbounded Python arithmetic as the reference for the Rust word operations.
    axes = [
        f"randint 0..{2**63}", f"randint 0..{2**64-1}",
        f"randint {-2**127}..{2**127-1}", f"randint {-2**126-7}..{2**80+3}",
        f"randint {-2**100-193}..{-2**100-193}",
        f"strat 0..1 in {2**63+1}", f"strat 0..1 in {11*2**64+19}",
    ]
    indices = [0, 1, 65536, 2**63, 2**64-2]
    cases = []
    for axis in axes:
        src = f"gen 1\nbatch limits/word\nclaim sampled\ncall F(a)\na = {axis}\nspace sample {M64} of (a) seed 1"
        batch, = parse(src)
        cases.append({"source": src, "length": batch.length(), "vectors": [{"i": i, "arg": batch.args(i)[0]} for i in indices]})
    for axis in [f"around 0xffefffffffffffff {2**63}..{2**63}",
                 f"pow10 {-2**64}..{-2**64}", f"list 10^{-10**40}",
                 f"ints -1..1 step {10**40}"]:
        src = f"gen 1\nbatch limits/grid\nclaim finite\ncall F(a)\na = {axis}\nspace a"
        batch, = parse(src)
        cases.append({"source": src, "length": batch.length(), "vectors": [{"i": 0, "arg": batch.args(0)[0]}]})
    return cases


def write_mix_vectors():
    triples = [("binom.dist/large-n-sampled", "p", 1), ("kinds/random", "l", 7)]
    mixv = [{"batch": bn, "axis": ax, "seed": sd, "key_text_utf8": f"dnacalc-gen/1\n{bn}\n{ax}\n{sd}", "key": f"{key_of(bn, ax, sd):016x}",
             "mix": [{"i": i, "u": f"{mix(key_of(bn, ax, sd), i):016x}"} for i in list(range(12)) + [65535, 65536, 3999999, 2 ** 40]]} for bn, ax, sd in triples]
    u = mix(key_of(*triples[0]), 5)
    v = mix(key_of(*triples[0], "\nmantissa"), 5)
    red = {"u": f"{u:016x}", "mulhi(u, 6)": mulhi(u, 6), "mulhi(u, 3999)": mulhi(u, 3999), "mulhi(u, 2^40)": mulhi(u, 2 ** 40),
           "uniform 0..1 bits": f"{f2b((u >> 11) * 2.0 ** -53):016x}", "mantissa bits": f"{0x3FF0000000000000 | (u >> 12):016x}",
           "loguniform 2^7..2^31 bits": f"{((7 + mulhi(u, 24) + 1023) << 52) | (v & ((1 << 52) - 1)):016x}"}
    json.dump({"format": "dnacalc-gen-golden-mix/1", "definition": "mix(key, i) = splitmix64 output function of (key + (i + 1) * 0x9E3779B97F4A7C15) mod 2^64; "
               "key = first 8 bytes, big-endian, of SHA-256(UTF-8 'dnacalc-gen/1' LF batch LF axis LF decimal seed)", "streams": mixv, "reductions": red, "wide_integer_inputs": wide_integer_vectors()},
              open("golden-mix.json", "w"), indent=1)


if __name__ == "__main__":
    jobs = [(f, b.name) for f in FILES for b in load(f)]
    jobs.sort(key=lambda j: -len(next(x for x in load(j[0]) if x.name == j[1])))
    with multiprocessing.Pool(int(sys.argv[1]) if len(sys.argv) > 1 else 4) as pool: res = pool.map(work, jobs, chunksize=1)
    order = {j: k for k, j in enumerate((f, b.name) for f in FILES for b in load(f))}
    res.sort(key=lambda r: order[(r["file"], r["name"])])
    for r in res: print(f"{r['name']:38s} {r['len']:>10,d} rows  {r.pop('_seconds'):6.1f} s  all {r['all_args_sha256']}" + (f"  distinct {r['distinct_invocations']:,d}" if "distinct_invocations" in r else ""))
    json.dump({"format": "dnacalc-gen-golden/1", "language": "dnacalc-gen/1",
               "argument_line": "tokens of call 0 joined by ',' then LF; number = 16 lower-case hex digits of the binary64 bits",
               "batches": res}, open("golden.json", "w"), indent=1)
    write_mix_vectors()
    print("wrote golden.json, golden-mix.json")
