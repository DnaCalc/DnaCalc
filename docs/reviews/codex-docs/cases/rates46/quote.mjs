import { Engine } from "dnacalc";
import { readFileSync, writeFileSync } from "node:fs";

for (const locale of ["de-DE", "en-ZA", "fr-FR", "en-US"]) {
    const engine = new Engine({ locale });
    const path = locale + ".xlsx";
    const book = engine.openWorkbook(readFileSync(path), path);
    const cell = address => book.application.get("Range", address);
    for (const row of [4, 7]) {
        cell("C"+row+":E"+row).call("ClearContents");
        const shown = cell("B"+row).get("Text");
        cell("C"+row).set("Value2", shown);
        book.enter("D"+row, shown);
        cell("E"+row).set("Value2", cell("B"+row).get("Value2"));
        book.calculate(true);
        console.log(locale, shown, book.get("B"+row+":E"+(row+2)));
    }
    writeFileSync("node-"+path, book.save());
    engine.close();
}
