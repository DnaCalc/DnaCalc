import dnacalc

with dnacalc.Engine(locale="de-DE") as engine:
    @engine.function
    def SALES_TAX(net: float):
        return net * 0.15

    book = engine.new_workbook()
    book["A1:A3"] = ["1.200", "1.200,00", 1200]
    for row in range(1, 4):
        book[f"B{row}"] = f"=VALUE(A{row})"
        book[f"C{row}"] = f"=SALES_TAX(A{row})"
        book[f"D{row}"] = f"=SALES_TAX(B{row})"
    for row in book["A1:D3"]:
        print(row)
    book.save("tax.xlsx")
    book.close()
    print("Reopened", engine.open_workbook("tax.xlsx")["A1:D1"])
