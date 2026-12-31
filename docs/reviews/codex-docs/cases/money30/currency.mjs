import { Engine } from "dnacalc";
import { readFileSync, writeFileSync } from "node:fs";

function show(book) {
    book.calculate(true);
    for (const row of [4, 5, 6]) {
        const cell = book.application.get("Range", "B" + row);
        console.log(row, cell.get("NumberFormat"), cell.get("Text"));
    }
}

for (const locale of ["en-GB", "ja-JP", "en-ZA", "en-US"]) {
    for (const [name, rows] of [["untouched", []], ["payment", [4]], ["copies", [5, 6]]]) {
        const path = "js-" + locale + "-" + name + ".xlsx";
        console.log(path);
        const engine = new Engine({ locale });
        const book = engine.openWorkbook(readFileSync("base.xlsx"), "base.xlsx");
        show(book);
        for (const row of rows) {
            const cell = book.application.get("Range", "B" + row);
            cell.set("NumberFormat", cell.get("NumberFormat"));
        }
        show(book);
        writeFileSync(path, book.save());
        engine.close();
        const check = new Engine({ locale });
        show(check.openWorkbook(readFileSync(path), path));
        check.close();
    }
}
