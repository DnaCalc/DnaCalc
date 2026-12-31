import { Engine } from "dnacalc";
import { readFileSync, writeFileSync } from "node:fs";

function inspect(book) {
    book.calculate(true);
    console.log("Sorted cells", book.get("B2:B4").map(row => String(row[0])));
    for (const address of ["B2", "C2"]) {
        for (const step of book.steps(address))
            console.log("  ".repeat(step.depth) + step.text, "=", String(step.value));
    }
}

for (const [name, middle] of [["empty-text", ""], ["label", "Hold"], ["clear", null]]) {
    const filename = "js-" + name + ".xlsx";
    console.log(filename);
    const engine = new Engine();
    const book = engine.newWorkbook();
    book.set("A1:C1", [["Sales", "Sorted", "Bill"]]);
    book.set("A2:A4", [150, 200, 65]);
    book.set("B3", middle);
    book.set("B2", "=SORT(A2:A4)");
    book.set("C2", "=IFERROR(SUM(B2#),0)");
    book.application.get("Range", "A1:C4").set("ColumnWidth", 14);
    inspect(book);
    writeFileSync(filename, book.save());
    engine.close();
    const check = new Engine();
    inspect(check.openWorkbook(readFileSync(filename), filename));
    check.close();
}
