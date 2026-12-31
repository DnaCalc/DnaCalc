import { Engine } from "dnacalc";
import { readFileSync, writeFileSync } from "node:fs";

for (const name of ["rule", "direct", "text"]) {
    for (const [tag, columns] of [["ticket", [1]], ["depot", [1, 2]], ["all", [1, 2, 3, 4]]]) {
        const engine = new Engine();
        const file = name + ".xlsx";
        const book = engine.openWorkbook(readFileSync(file), file);
        book.calculate(true);
        book.application.get("Range", "A1:D5").call("RemoveDuplicates", columns, 1);
        book.calculate(true);
        console.log(name, tag, book.get("D7"));
        writeFileSync("node-" + name + "-" + tag + ".xlsx", book.save());
        engine.close();
    }
}
