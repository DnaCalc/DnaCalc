from dnacalc import Engine, Cells, CellError

with Engine() as e:
    b = e.new_workbook()
    b["A1:G1"] = [["Posted", "Pending", "List", "Cells", "Sheet", "Largest", "If error"]]
    b.application.get("Range", "A1:G7").ColumnWidth = 13
    for row, col, extra in [(2, "A", 0), (3, "B", CellError.NA)]:
        sales = [100, -25, extra, 200, -35, 120]
        address = f"{col}2:{col}7"
        b[address] = sales
        b[f"C{row}"] = e.AGGREGATE(9, 6, sales)
        b[f"D{row}"] = e.AGGREGATE(9, 6, Cells(sales))
        b[f"E{row}"] = f"=AGGREGATE(9,6,{address})"
        b[f"F{row}"] = e.AGGREGATE(14, 6, sales, 1)
        b[f"G{row}"] = f"=IFERROR(C{row},0)"
        print(b[f"C{row}:G{row}"])
    b.save("py-branches.xlsx")
