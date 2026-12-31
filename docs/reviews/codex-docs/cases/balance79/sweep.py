"""Compare exact-cent tenders with decimal and custom Stop checks."""
from dnacalc import Engine, ExcelError

with Engine() as engine:
    for file in ["bill", "custom", "rounded", "addition"]:
        b = engine.open_workbook(file + ".xlsx")
        paid = b.application.get("Range", "D2")
        refused = []
        for net in range(1, 1001):
            b["B2"] = net
            cents = net * 115
            tender = f"{cents // 100}.{cents % 100:02}"
            b["B4"] = cents / 100
            assert b["D4"] and b["F4"]
            assert b.application.get("Range", "C2").Text.replace(",", "") == tender
            try:
                b.enter("D2", tender)
                accepted = True
            except ExcelError as error:
                assert "Over bill" in str(error), error
                refused.append(net)
                accepted = False
            b["D2"] = cents / 100
            assert paid.Validation.Value == accepted
            assert b["E2"] == 0 and b["F2"] == "RELEASE"
        print(file, len(refused), "refusals", refused[:8])
        b.close()
