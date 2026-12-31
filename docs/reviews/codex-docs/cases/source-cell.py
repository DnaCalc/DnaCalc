import dnacalc
engine = dnacalc.Engine(seed=3)
f = engine.formula("=IF(RAND()<0.5,A1,A2)")
f["A1:A2"] = [100, 200]
print(f.value, f.reads)
print(f.value, f.reads)
engine.close()

calls = []
engine = dnacalc.Engine()
@engine.function
def IN_STOCK():
    calls.append(1)
    return len(calls) == 1

f = engine.formula("=IF(IN_STOCK(),A1,A2)")
f["A1:A2"] = [100, 200]
print("before", len(calls))
v = f.value
print("value", v, "calls", len(calls))
print("reads", f.reads, "calls", len(calls))
engine.close()
