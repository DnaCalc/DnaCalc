"""Copy the displayed charge onto two receipts using each number format."""
import dnacalc
for locale in ("en-US", "de-DE", "en-ZA", "fi-FI", "fr-FR"):
    for name in ("rule", "direct"):
        with dnacalc.Engine(locale=locale) as engine:
            book = engine.open_workbook(name + ".xlsx")
            book.calculate(True)
            sheet = book.application.ActiveSheet
            sheet.get("Range", "A1:E3").ColumnWidth = 16
            book["D1:E1"] = [["Using local", "Using standard"]]
            for row in ("2", "3"):
                price = sheet.get("Range", "C"+row)
                display = price.DisplayFormat
                local = sheet.get("Range", "D"+row)
                standard = sheet.get("Range", "E"+row)
                local.Value2 = standard.Value2 = price.Value2
                local.NumberFormatLocal = display.NumberFormatLocal
                standard.NumberFormat = display.NumberFormat
                print(locale, name, row, display.NumberFormatLocal,
                      display.NumberFormat, local.Text, standard.Text)
            book.save(f"py-{name}-{locale}.xlsx")
