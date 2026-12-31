import datetime
import dnacalc
import numpy as np
print(np.__version__)
engine = dnacalc.Engine()
book = engine.new_workbook()
dates = ["2026-12-24", "2026-12-25"]
for col, data in [("A", [datetime.date.fromisoformat(d) for d in dates]),
                  ("B", np.array(dates, dtype="datetime64[D]")),
                  ("C", np.array(dates, dtype="datetime64[ns]"))]:
    print(col, engine.MIN(data))
    book[f"{col}1:{col}2"] = data
    book[col + "3"] = f"={col}2-{col}1"
    book[col + "4"] = f"=YEAR({col}1)"
print(book["A1:C4"])
book.save("dates.xlsx")
engine.close()
engine = dnacalc.Engine()
print(engine.open_workbook("dates.xlsx")["A1:C4"])
engine.close()
