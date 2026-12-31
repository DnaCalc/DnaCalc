import dnacalc

with dnacalc.Engine() as engine:
    book = engine.new_workbook()
    book["A1:B3"] = [["Amount", 250_000], ["Months", 240], ["Rate", 0.0925]]
    book["B4"] = "=PMT(B3/12,B2,-B1)"

    @engine.function
    def RATE_FOR(score: float):
        return 0.0925 if score >= 700 else 0.115

    for score in ("712", '"pending"', "630"):
        book["B3"] = f"=RATE_FOR({score})"
        payment = book["B4"]
        problem = engine.failure
        print(score, book["B3"], round(payment, 2) if isinstance(payment, float) else payment,
              bool(problem), type(problem).__name__, isinstance(problem, Exception))
