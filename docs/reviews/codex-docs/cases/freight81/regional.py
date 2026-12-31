from dnacalc import Engine

for loc in ("en-US", "de-DE", "en-ZA","fr-FR", "en-GB", "de-CH", "sv-SE", "ja-JP"):
    with Engine(locale=loc) as e:
        for x in (0, 1, 9.25, 25.5, 100, 1500, 1500.75, -750, 125000):
            t = e.formula('=Amount&""', Amount=x).value
            f = e.formula("=SUM(Goods,Delivery)", Goods=t, Delivery=75)
            results = [e.SUM(t,75), f.value, e.formula(f.text,Goods=e.VALUE(t),Delivery=75).value]
            f.name("Goods", '="'+t+'"')
            results.append(f.value)
            if results != [x+75,75,x+75,x+75]:print(loc,x,t,results)
