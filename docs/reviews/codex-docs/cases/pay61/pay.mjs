import { Engine } from "dnacalc";
import { TAKE, SUM, IFERROR } from "dnacalc/functions";
import fs from "node:fs";

for (const name of ["orders", "approved", "stopped"]) {
    const engine = new Engine();
    const file = name + ".xlsx";
    const book = engine.openWorkbook(fs.readFileSync(file), file);
    book.calculate(true);
    const count = "IF(D1,D2,)";
    const part = book.part("D5", count);
    const trace = book.steps("D5").find(s => s.text === count).value;
    const root = book.steps("D3").find(s => s.depth === 0).value;
    console.log(name, book.get("D1:D7"), part, trace, root);
    for (const rows of [book.get("D3"), part, trace]) {
        const taken = TAKE(book.get("B2:B4"), rows, 1);
        console.log(rows, taken, IFERROR(SUM(taken), 0));
    }
    fs.writeFileSync("node-" + file, book.save());
    engine.close();
}
