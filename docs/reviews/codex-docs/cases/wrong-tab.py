import dnacalc

def show(book):
    excel = book.application
    print("First and active", excel.ActiveWorkbook.get("Worksheets", 1).Name, excel.ActiveSheet.Name)
    print("B1 by address and Range", book["B1"], excel.get("Range", "B1").Value2)
    print("Sheet1 and Notes", book["Sheet1!B1"], book["Notes!B1"])

engine = dnacalc.Engine()
book = engine.new_workbook()
book["A1:B1"] = [["Amount", 250000]]
excel = book.application
sheet = excel.ActiveWorkbook.Worksheets.call("Add")
sheet.Name = "Notes"
show(book)
book["B1"] = 10
show(book)
book.save("two.xlsx")
engine.close()

engine = dnacalc.Engine()
show(engine.open_workbook("two.xlsx"))
engine.close()
