from pathlib import Path
import dnacalc

for region, units in [("North", 100), ("South", 200)]:
    with dnacalc.Engine() as engine:
        book = engine.new_workbook()
        book["A1:B1"] = [["Units", "Charge"]]
        book["A2"] = units
        book["B2"] = "=A2*10"
        book.save(region + ".xlsx")

for mode in ("activate", "direct"):
    with dnacalc.Engine() as engine:
        north, south = [engine.open_workbook(Path(region + ".xlsx").resolve())
                        for region in ("North", "South")]
        app = north.application
        target = app.Workbooks.get("Item", "South.xlsx")
        print(mode, "selected", target.Name)
        if mode == "activate":
            target.call("Activate")
            app.get("Range", "A2").Value2 = 250
        else:
            target.get("Worksheets", 1).get("Range", "A2").Value2 = 250
        print("active", app.ActiveWorkbook.Name)
        north.save(mode + "-North.xlsx")
        south.save(mode + "-South.xlsx")
    with dnacalc.Engine() as engine:
        for region in ("North", "South"):
            b = engine.open_workbook(mode + "-" + region + ".xlsx")
            print(region, b["A2:B2"])
