import { Engine } from "dnacalc";
import { readFileSync, writeFileSync } from "node:fs";

function explain(book) {
    book.calculate(true);
    console.log("Other price", String(book.get("B3")), book.why("B3"));
    for (const addr of ["C1", "C2", "C3", "C4"]) {
        console.log(addr, book.get(addr), book.why(addr));
        try {
            const steps = book.steps(addr);
            console.log("Steps", steps.length, steps.at(-1).value);
        } catch (error) {
            console.log("Steps refused", error.message);
        }
    }
}

for (const [name, price] of [["number", 20], ["error", "=1/0"],
                            ["pending", '=STOCKHISTORY("MSFT", 46000)']]) {
    const filename = "js-" + name + ".xlsx";
    console.log(filename);
    const engine = new Engine();
    const book = engine.newWorkbook();
    book.set("A1:B3", [["bread", 18.5], ["milk", 21.99], ["other", null]]);
    book.set("B3", price);
    book.set("C1", '=XLOOKUP("milk",A1:A3,B1:B3)');
    book.set("C2", '=ROUND(6*XLOOKUP("milk",A1:A3,B1:B3),2)');
    book.set("C3", '=ROUND(6*XLOOKUP("milk",A1:A2,B1:B2),2)');
    book.set("C4", '=ROUND(6*C1,2)');
    explain(book);
    writeFileSync(filename, book.save());
    engine.close();
    const check = new Engine();
    explain(check.openWorkbook(readFileSync(filename), filename));
    check.close();
}
