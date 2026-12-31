import dnacalc

with dnacalc.Engine() as engine:
    @engine.function
    def RATE_FOR(score: float):
        return 0.0925 if score >= 700 else 0.115

    loan = engine.new_workbook()
    loan["A1:B2"] = [["Blue", 712], ["Green", 630]]
    loan["D1:D3"] = ["Blue", "Green", "Red"]
    for row in range(1, 4):
        loan[f"E{row}"] = f'=XLOOKUP(D{row},A$1:A$2,B$1:B$2,"")'
        loan[f"F{row}"] = f"=RATE_FOR(E{row})"
        loan[f"G{row}"] = f"=PMT(F{row}/12,240,-250000)"
        loan[f"H{row}"] = f"=IF(ISNUMBER(E{row}),RATE_FOR(E{row}),NA())"
    print(loan["D1:H3"])
    loan.save("empty-score.xlsx")
