import { Engine } from "dnacalc";
import { readFileSync, writeFileSync } from "node:fs";

const engine = new Engine();
const book = engine.openWorkbook(readFileSync("months.xlsx"), "months.xlsx");
const months = ["Jan", "Feb", "Mar"];
const text = "=units*INDEX(Sheet1!$B$2:$B$13,SHEET()-1)";
function preview(formula, argument) {
    const f = argument ? engine.formula(formula, { units: 10 }) : engine.formula(formula);
    f.set("Sheet1!B2:B13", book.get("Sheet1!B2:B13")).set("Sheet1!D1", 10);
    for (const month of months) f.set(month + "!A1", month);
    if (!argument) f.name("units", "=Sheet1!$D$1");
    return f;
}
for (const [argument, column] of [[true, "D"], [false, "E"]]) {
    const quote = preview(text, argument);
    const position = preview("=SHEET()", argument);
    console.log(column, "sheets", preview("=SHEETS()", argument).value);
    for (const month of months) {
        const address = month + "!B1";
        quote.place(address);
        position.place(address);
        console.log(address, position.value, quote.problems, quote.reads, quote.value, book.get(address));
        book.set(month + "!" + column + "1", quote.value);
    }
}
book.calculate(true);
console.log(book.get("Sheet1!C3:F4"));
writeFileSync("node.xlsx", book.save());
engine.close();
