"""Run next to the unmodified local.xlsm test fixture. Leave its VBA project intact."""
from zipfile import ZipFile
from dnacalc import Engine

with Engine() as engine:
    book = engine.open_workbook("local.xlsm")
    book.application.get("Range", "A1:B36").call("ClearContents")
    book["A1:B4"] = [["Base", 150], ["Charge", None], ["Units", 6], ["Total", None]]
    book["B4"] = "=B2*B3"
    book.save("clean.xlsm")

with ZipFile("local.xlsm") as original, ZipFile("clean.xlsm") as output:
    assert original.read("xl/vbaProject.bin") == output.read("xl/vbaProject.bin")
