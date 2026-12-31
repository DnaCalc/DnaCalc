import { Engine } from "dnacalc";
import { readFileSync, writeFileSync } from "node:fs";

for (const file of ["number.xlsx", "text.xlsx", "short.xlsx"]) {
    for (const pass of ["first", "again"]) {
        const engine = new Engine();
        engine.define("LABEL_FOR", code => "Box-" + String(code));
        const name = pass === "first" ? file : "node-" + file;
        const book = engine.openWorkbook(readFileSync(name), name);
        book.calculate(true);
        console.log(name, book.get("A2:C3"), book.get("B5:C5"));
        if (pass === "first") writeFileSync("node-" + file, book.save());
        engine.close();
    }
}
