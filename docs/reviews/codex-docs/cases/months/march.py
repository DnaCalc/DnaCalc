import dnacalc

for fmt, label in [("TT-MMM-JJJJ", "short"), ("TT-MMMM-JJJJ", "long"), ("TT.MM.JJJJ", "digits")]:
    with dnacalc.Engine(locale="de-DE") as engine:
        book = engine.new_workbook()
        book["A1:E1"] = [["Original", "Label", "Entered", "Amount", "VALUE"]]
        book.application.get("Range", "A1:E5").ColumnWidth = 22
        for i, amount in enumerate([100, 250, 50], 2):
            book[f"A{i}"] = f"=DATE(2026,{i},24)"
            book[f"B{i}"] = f'=TEXT(A{i},"{fmt}")'
            book.enter(f"C{i}", book[f"B{i}"])
            book[f"D{i}"] = amount
            book[f"E{i}"] = f"=VALUE(B{i})"
        for col in ("A", "C"):
            book[col + "5"] = f'=SUMIF({col}2:{col}4,"<="&DATE(2026,4,30),D2:D4)'
        book.save(label + ".xlsx")
    with dnacalc.Engine(locale="de-DE") as engine:
        book = engine.open_workbook(label + ".xlsx")
        print(label, *book["A2:E5"], sep="\n")
