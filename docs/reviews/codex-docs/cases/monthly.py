from pathlib import Path
import dnacalc

for month, sales in [("Jan", 100), ("Feb", 200)]:
    with dnacalc.Engine() as e:
        Path(month).mkdir()
        book = e.new_workbook()
        book["A1"] = sales
        book["B1"] = "=A1*10"
        book.save(month + "/Sales.xlsx")

for key in ("Name", "FullName"):
    with dnacalc.Engine() as e:
        jan, feb = [e.open_workbook(str(Path(month, "Sales.xlsx").resolve()))
                    for month in ("Jan", "Feb")]
        app = feb.application
        active = app.ActiveWorkbook
        target = app.Workbooks.get("Item", active.get(key))
        print(key, "active", Path(active.FullName).parent.name,
              "selected", Path(target.FullName).parent.name)
        target.get("Worksheets", 1).get("Range", "A1").Value2 = 250
        jan.save(key + "-Jan.xlsx")
        feb.save(key + "-Feb.xlsx")
    with dnacalc.Engine() as e:
        for month in ("Jan", "Feb"):
            print(month, e.open_workbook(key + "-" + month + ".xlsx")["A1:B1"])
