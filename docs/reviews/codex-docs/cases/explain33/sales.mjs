import { Engine } from "dnacalc";
import { readFileSync } from "node:fs";
const engine = new Engine();
const book = engine.openWorkbook(readFileSync("sales.xlsx"),"sales.xlsx");
book.calculate(true);
for (let i=6; i<=11; i++) {
    const address = "B"+i;
    console.log(book.formula(address),book.get(address));
    try {
        console.log("Final",book.steps(address).at(-1).value);
    } catch (exc) {
        console.log("Refused",exc.message);
    }
}
engine.close();
