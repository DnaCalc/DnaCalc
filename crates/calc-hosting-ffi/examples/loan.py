"""A workbook as the model, a function of ours in it, its formula looked into, and Excel's object model for the looks.
The same as loan.c and Loan/Program.cs."""
import dnacalc

with dnacalc.Engine() as engine:
    @engine.function
    def RATE_FOR(score: float):
        return 0.0925 if score >= 700 else 0.115

    book = engine.new_workbook()
    book["A1:B3"] = [["Amount", 250000], ["Months", 240], ["Score", 712]]
    book["A4"] = "Payment"
    book["B4"] = "=PMT(RATE_FOR(B3)/12, B2, -B1)"
    print("payment at 712:", round(book["B4"], 2))
    book["B3"] = 640
    print("payment at 640:", round(book["B4"], 2))

    book["B5"] = "=B4*B2-B1"
    for step in book.steps("B5"):
        print(f"  {step.text} = {step.value:.2f}")

    book["D1"] = "=SORT(B1:B3)"
    print("a spill:", book["D1:D3"])
    book["E1"] = "=1/0"
    print("an Excel error is a value:", book["E1"])

    excel = book.application
    excel.get("Range", "A1:A4").Font.Bold = True
    sheet = excel.ActiveWorkbook.Worksheets.call("Add")
    sheet.Name = "Notes"
    print("sheets:", excel.ActiveWorkbook.Worksheets.Count, "active:", excel.ActiveSheet.Name)
    book.save("loan-from-python.xlsx")
