import dnacalc

engine = dnacalc.Engine()
for sheet in ("Roster", "Names"):
    f = engine.formula(f"=fee*COUNTA({sheet}!A1:A3)", fee=25)
    f[f"{sheet}!A1:A3"] = [10, 11, 12]
    print(sheet, f.problems, f.value)
    f[f"{sheet}!A1"] = 19
    print(sheet, f.problems, f.value)
engine.close()
