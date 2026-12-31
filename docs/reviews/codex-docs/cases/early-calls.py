import dnacalc
engine = dnacalc.Engine()
calls = []

@engine.function
def RATE_FOR(score: float):
    calls.append(score)
    return 0.0925 if score >= 700 else 0.115

book = engine.new_workbook()
book["A1"] = 690
book["B1"] = "=RATE_FOR(A1)"
print("after formula", calls)
for score in [698, 699, 701]:
    book["A1"] = score
print("before first read", calls)
print("first read", book["B1"], calls)
engine.close()
