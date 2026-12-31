import dnacalc

with dnacalc.Engine() as engine:
    book = engine.new_workbook()
    book["A1:B3"] = [["Amount", 250_000], ["Months", 240], ["Rate", 0.0925]]
    book["A4"] = "Payment"
    book["B4"] = "=PMT(B3/12, B2, -B1)"
    book["B3"] = 0.115
    book["C4"] = "Previous payment"
    book["D4"] = 2300
    for formula in ("=PMT(B3/12, B2, -B1)",
                    "=IFERROR(PMT(B3/12, B2, -B1), D4)",
                    "=IFERROR(PMT(B3/12, B2, -B1), 2300)"):
        book["B4"] = formula
        print(formula, book["B4"])
        try:
            for step in book.steps("B4"):
                print("  " * step.depth + step.text, "=", round(step.value, 4))
        except TypeError as error:
            print("Stopped on", step.text, step.value, error)
            book.save("fallback.xlsx")
            for step in book.steps("B4"):
                if step.value is dnacalc.Missing:
                    print(step.text, "unused")
                elif step.depth == 0:
                    print("Payment", round(step.value, 2))
