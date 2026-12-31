"""Select each offer independently, keeping the original files."""
from dnacalc import Engine

for source in ("old", "book"):
    for choice in ("Standard", "Low monthly"):
        with Engine() as engine:
            book = engine.open_workbook(source + ".xlsx")
            sheet = book.application.ActiveSheet
            offer = sheet.get("Scenarios", choice)
            print(source, choice, offer.ChangingCells.Address, offer.Values)
            offer.call("Show")
            book.calculate(True)
            print("Monthly", book["B4"], "Last", book["B7"], "Total", book["B8"])
            book.save(source + "-" + choice.split()[0] + ".xlsx")
