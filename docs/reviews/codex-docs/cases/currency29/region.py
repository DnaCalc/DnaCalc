from dnacalc import Engine
for locale, payment in [('fr-CA','150 $'), ('en-CA','$150'), ('fr-CH','CHF 150'),
                        ('it-CH','CHF 150'), ('de-CH','CHF 150')]:
    with Engine(locale=locale) as engine:
        book=engine.open_workbook('bill.xlsx')
        book.enter('B2',payment)
        book.calculate(True)
        print(locale,book['B2:B5'],engine.DOLLAR(1050,2))
        book.save(locale+'-py.xlsx')
