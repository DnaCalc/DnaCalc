from dnacalc import Engine

for mode in ("no check", "check", "check twice", "blank", "broken"):
    with Engine() as engine:
        calls = []

        @engine.function
        def RATE_FOR(score: float):
            calls.append(score)
            return 0.0925 if score >= 700 else 0.115

        text = {"blank": "=RATE_FOR(A1)", "broken": "=RATE_FOR(712"}.get(mode, "=RATE_FOR(712)")
        preview = engine.formula(text)
        assert calls == []
        for _ in range({"no check": 0, "check twice": 2}.get(mode, 1)):
            print(mode, preview.problems, "before workbook", calls)
        if mode in ("blank", "broken"):
            continue
        book = engine.new_workbook()
        book["A1:B3"] = [["Amount", 250_000], ["Months", 240], ["Rate", 0.0925]]
        book["A4"] = "Payment"
        book["B4"] = "=PMT(B3/12, B2, -B1)"
        book["B3"] = text
        print(mode, round(book["B4"], 2), "after quote", calls)
