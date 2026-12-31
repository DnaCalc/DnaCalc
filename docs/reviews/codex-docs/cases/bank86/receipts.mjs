import {Engine} from "dnacalc";
import {readFileSync, writeFileSync} from "node:fs";

for (const [name, separators] of [["explicit", [".", ","]], ["default", []]]) {
    const engine = new Engine();
    const book = engine.openWorkbook(readFileSync("bank.xlsx"), "bank.xlsx");
    book.calculate(true);
    const range = address => book.application.get("Range", address);
    console.log(name, range("A2:A4").call(
        "TextToColumns", range("B2"), 1, 1, false, false, false, false, false,
        true, "|", [[1, 2], [2, 4], [3, 1]], ...separators));
    book.calculate(true);
    console.log(range("B2:D4").get("Value2"), range("C2").get("Text"), book.get("D6:D8"));
    writeFileSync("node-" + name + ".xlsx", book.save());
    engine.close();
}
