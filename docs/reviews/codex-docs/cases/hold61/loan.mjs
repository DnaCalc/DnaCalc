import fs from "node:fs";
import { Engine, CellError } from "dnacalc";

for (const [label, pending] of [["null",null], ["undefined",undefined]]) {
    const engine = new Engine();
    const rate = score => score >= 680 && score < 700 ? pending : score >= 700 ? 0.0925 : 0.115;
    engine.define("RATE_FOR", rate);
    engine.define("CHECKED_RATE", score => rate(score) ?? CellError.NA);
    const book = engine.openWorkbook(fs.readFileSync("loan.xlsx"), "loan.xlsx");
    book.calculate(true);
    console.log(label, book.get("A5:H8"), book.get("H10"), engine.failure("RATE_FOR"));
    fs.writeFileSync(label + ".xlsx", book.save());
    book.set("A6", 712).calculate(true);
    console.log(book.get("A6:H6"));
    fs.writeFileSync("approved-" + label + ".xlsx", book.save());
    engine.close();
}
