from dnacalc import Cells, Engine, Missing
from dnacalc.functions import COUNTA, COUNTBLANK, ROWS

with Engine() as engine:
    for name, scores in [("missing", [12, Missing, 18]), ("none", [12, None, 18])]:
        book = engine.new_workbook()
        book["A1:A3"] = scores
        book["B1"] = "=COUNTA(A1:A3)"
        book["B2"] = "=B1/ROWS(A1:A3)"
        book.save(name + ".xlsx")
        reopened = engine.open_workbook(name + ".xlsx")
        print(name, "array", COUNTA(scores), "of", ROWS(scores),
              "blanks", COUNTBLANK(scores), "as cells", engine.COUNTA(Cells(scores)),
              "saved", reopened["B1"], "rate", reopened["B2"], "middle", reopened["A2"])
