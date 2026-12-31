"""Post a deposit using Tea's internal link. The receipt register stays in place."""
from dnacalc import Engine

with Engine() as e:
    book = e.open_workbook("dispatch.xlsx")
    sheet = book.application.ActiveSheet
    book["A7:C10"] = [["Register", "Received", "Still due"],
                      ["Milk", 0, None], ["Tea", 0, None], ["Bread", 0, None]]
    for row in range(2, 5):
        sheet.Hyperlinks.call("Add", sheet.get("Range", "A" + str(row)), "", f"Sheet1!B{row+6}")
        book[f"C{row+6}"] = f"=SUMIF(A2:A4,A{row+6},C2:C4)-B{row+6}"
    book["A11"] = "Balance"
    book["C11"] = "=SUM(C8:C10)"
    book.save("register.xlsx")

for method in ("kept", "again", "before"):
    with Engine() as e:
        book = e.open_workbook("register.xlsx")
        app = book.application
        def link(address):
            return app.get("Range", address).Hyperlinks.get("Item", 1)
        def post(item):
            assert not item.Address and item.SubAddress in ("Sheet1!B9", "Sheet1!B10")
            item.call("Follow")
            print(method, item.SubAddress, app.ActiveCell.Address)
            app.ActiveCell.Value2 = 750
        tea = link("A3")
        assert book["A3"] == "Tea" and tea.SubAddress == "Sheet1!B9"
        if method == "before":
            post(tea)
        app.get("Range", "A2:C4").call("Sort", app.get("Range", "B2"), 2)
        assert book["A2"] == "Tea" and link("A2").SubAddress == "Sheet1!B9"
        if method != "before":
            post(tea if method == "kept" else link("A2"))
        book.calculate(True)
        print(book["A8:C11"])
        book.save("deposit-" + method + ".xlsx")
