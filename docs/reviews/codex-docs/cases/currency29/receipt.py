from dnacalc import Engine
for locale in ['sv-SE','pl-PL','da-DK','ru-RU','cs-CZ','hu-HU','nb-NO','de-DE']:
    with Engine(locale=locale) as engine:
        book=engine.open_workbook('bill.xlsx')
        book['A6']='Receipt'
        book['B6']='=DOLLAR(150,2)'
        book['A7']='Read back'
        book['B7']='=VALUE(B6)'
        book.calculate(True)
        text=book['B6']
        book.enter('B2',text)
        book.calculate(True)
        print(locale,book['B2:B7'],engine.VALUE(text))
        book.save(locale+'-py.xlsx')
