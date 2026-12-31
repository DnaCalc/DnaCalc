from dnacalc import Engine, ExcelError

limits = [
    'XLOOKUP(E1,A2:A4,B2:B4)',
    'INDEX(B2:B4,XMATCH(E1,A2:A4))',
    'INDEX(B2:B4,MATCH(E1,A2:A4,0))',
    'VLOOKUP(E1,A2:B4,2,FALSE)',
    'SUMIF(A2:A4,E1,B2:B4)',
    'SUMIFS(B2:B4,A2:A4,E1)',
    'MAXIFS(B2:B4,A2:A4,E1)',
    'MINIFS(B2:B4,A2:A4,E1)',
    'IFS(E1="Tea",6,TRUE,20)',
    'IF(E1="Tea",6,20)',
    'SWITCH(E1,"Tea",6,20)',
    'IFNA(VLOOKUP(E1,A2:B4,2,FALSE),20)',
    'INDEX(FILTER(B2:B4,A2:A4=E1),1)',
]

for locale in ("en-US", "en-ZA", "de-DE", "fr-FR", "ja-JP"):
    for formula in limits:
        for copy in (True, False):
            with Engine(locale=locale) as engine:
                book = engine.open_workbook("base.xlsx")
                book["E3"] = "=IFERROR(" + formula + ",20)"
                assert book["E3"] == 6
                rule = book.application.get("Range", "E2").Validation
                rule.call("Add", 1, 1, 8, book.formula("E3") if copy else "=E3")
                rule.ShowError = True
                allowed = []
                for count in (6, 7, 20, 21):
                    try:
                        book.enter("E2", str(count))
                        allowed.append(count)
                    except ExcelError as why:
                        assert "validation restrictions" in str(why)
                print(locale, formula, "text" if copy else "cell", *allowed, sep="\t")
