import { Engine } from "dnacalc";
import { readFileSync, writeFileSync } from "node:fs";

for (const locale of ["de-DE", "en-GB", "nl-NL", "fr-FR", "en-US", "en-ZA", "es-ES", "it-IT"]) {
    const e = new Engine({locale});
    const file = locale + ".xlsx";
    const book = e.openWorkbook(readFileSync(file), file);
    book.calculate(true);
    for (let r = 2; r <= 5; r++) {
        const label = book.get("C" + r);
        console.log(locale, label, e.VALUE(label),
                    e.COUNTIFS(book.get("C2:C5"), book.get("B" + r)),
                    e.COUNTIFS(book.get("B2:B5"), label), book.get("D" + r + ":F" + r));
    }
    writeFileSync("js-" + file, book.save());
    e.close();
}
