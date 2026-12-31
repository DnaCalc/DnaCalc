from dnacalc import Engine

for region in ["en-US", "de-DE", "en-ZA", "fr-FR"]:
    for field in ["Formula2", "Value2"]:
        with Engine(locale=region) as engine:
            book = engine.new_workbook()
            rows = [(h,h+8) for h in range(16)]
            for i,(start,finish) in enumerate(rows,1):
                book.enter(f"A{i}",f"{start:02}:00")
                book.enter(f"B{i}",f"{finish:02}:00")
                book[f"C{i}"] = f"=INT((B{i}-A{i})*24)"
                book[f"D{i}"] = f"=INT(ROUND((B{i}-A{i})*86400,0)/3600)"
            times = book.application.get("Range","A1:B16")
            before = book["C1:D16"]
            original = book["A1:B16"]
            assert getattr(times,field) == original
            setattr(times,field,original)
            book.calculate(True)
            after = book["C1:D16"]
            changed = sum(a!=b for x,y in zip(original,book["A1:B16"]) for a,b in zip(x,y))
            print(region,field,"times changed",changed,"short before",sum(c<8 for c,d in before),
                  "short after",sum(c<8 for c,d in after),
                  "8 to 7",sum(a==8 and c==7 for (a,b),(c,d) in zip(before,after)),
                  "7 to 8",sum(a==7 and c==8 for (a,b),(c,d) in zip(before,after)))
            assert all(d == 8 for c,d in before+after)
