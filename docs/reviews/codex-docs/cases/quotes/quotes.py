import dnacalc

for locale in ("en-US", "en-ZA", "en-GB", "de-DE"):
    with dnacalc.Engine(locale=locale) as engine:
        book = engine.new_workbook()
        book.application.get("Range", "A1:C3").ColumnWidth = 17
        book["A1:C1"] = [["Cell", "Preview", "Local preview"]]
        print(locale)
        for row, (expr, fmt) in enumerate((
                ("=0.0925", "0.00%"),
                ("=PMT(0.0925/12,240,-250000)", "#,##0.00")), 2):
            cell = "A" + str(row)
            book[cell] = expr
            area = book.application.get("Range", cell)
            area.NumberFormat = fmt
            preview = engine.formula(expr)
            book["B" + str(row)] = preview.shown(fmt)
            book["C" + str(row)] = preview.shown(area.NumberFormatLocal)
            print(fmt, preview.shown(fmt), area.Text,
                  area.NumberFormatLocal, preview.shown(area.NumberFormatLocal))
        book.save(locale + ".xlsx")
