import { Engine } from "dnacalc";
import { readFileSync, writeFileSync } from "node:fs";

for (const calendar of [1900,1904]) {
    const engine = new Engine({date1904: calendar===1904});
    for (const year of [1900,1904]) {
        const file = "bill-" + year + ".xlsx";
        const book = engine.openWorkbook(readFileSync(file),file);
        book.calculate(true);
        const day = book.get("A2");
        book.set("B2",engine.WORKDAY(day,1));
        book.set("C2",book.application.get("WorksheetFunction").call("WorkDay",day,1));
        book.calculate(true);
        console.log(calendar,year,book.get("A2:E2"),book.get("B3:D3"));
        writeFileSync("js-" + calendar + "-" + year + ".xlsx",book.save());
    }
    engine.close();
}
