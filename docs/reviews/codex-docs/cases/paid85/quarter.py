"""Compare entering two quarterly totals on a sheet with a hidden running subtotal."""
import json
import pexpect
import shutil
import subprocess
from dnacalc import Engine

for name in ("running", "visible", "clear"):
    with Engine() as engine:
        book = engine.new_workbook()
        book["A1:F3"] = [["Order", "January", "February", "To Feb", "March", "Quarter"],
                         ["Tea", 750, 1500, None, 2250, None],
                         ["Bread", 1500, 750, None, 750, None]]
        sheet = book.application.ActiveSheet
        sheet.get("Range", "A1:H4").ColumnWidth = 12
        sheet.get("Range", "A1:H4").RowHeight = 22
        for row in (2, 3):
            if name != "clear":
                book[f"D{row}"] = f"=SUBTOTAL(109,B{row}:C{row})"
            book[f"H{row}"] = f"=B{row}+C{row}+E{row}"
        if name != "visible":
            sheet.get("Range", "D1").EntireColumn.Hidden = True
        book["A4"] = "Total"
        book["F4"] = "=SUM(F2:F3)"
        book["H4"] = "=SUM(H2:H3)"
        sheet.PageSetup.PrintArea = "$A$1:$F$4"
        book.calculate(True)
        book.save(name + ".xlsx")

    for action, keys in [("sum", ["\x1b="]), ("full", ["=SUBTOTAL(109,B2:E2)", "\x1b[13;5u"]),
                         ("count", ["/", "Count Numbers", "\r"]), ("mean", ["/", "Average", "\r"])]:
        path = name + "-" + action + ".xlsx"
        shutil.copyfile(name + ".xlsx", path)
        with pexpect.spawn("dnacalc", ["tui", path, "--locale", "en-US"], encoding="utf8",
                           timeout=15, dimensions=(26, 126)) as term:
            term.expect_exact("F1 keys")
            for key in ["\x07", "F2:F3", "\r"] + keys + ["\x13"]:
                term.send(key)
            term.expect_exact("Saved")
            term.send("\x11")
            term.expect(pexpect.EOF)
        assert term.exitstatus == 0
        subprocess.check_output(["dnacalc", "print", path, "--out", path + ".pdf"])
        diff = json.loads(subprocess.check_output(["dnacalc", "diff", path, "--json"]))
        with Engine() as engine:
            book = engine.open_workbook(path)
            book.calculate(True)
            print(path, diff["matched"], book.formula("F2"), book.formula("F3"),
                  book["F2:F4"], book["H4"], flush=True)
