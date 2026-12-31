from dnacalc import Engine

with Engine() as engine:
    for text in ("=LET(fee,20,A1+fee)", "=LET(FEE,20,A1+fee)", "=A1+fee"):
        f = engine.formula(text, fee=85)
        f["A1"] = 100
        fee = next(step for step in f.steps if step.text == "fee")
        print(text, f.value, fee.start, fee.value, f.part(fee.text), f.part("A1+fee"))
