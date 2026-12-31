import { Engine, CellError } from "dnacalc";
import fs from "node:fs";

function rate(score) {
    if (score >= 680 && score < 700) return;
    return score >= 700 ? 0.0925 : 0.115;
}

const engine = new Engine();
engine.define("RATE_FOR", rate);
engine.define("CHECKED_RATE", score => rate(score) ?? CellError.NA);
const book = engine.openWorkbook(fs.readFileSync("loan.xlsx"), "loan.xlsx");
book.calculate(true);
console.log(book.get("B6:H6"));
fs.writeFileSync("bare-js.xlsx", book.save());
engine.close();
