import { Engine, CellError, DnaCalcError, Unsupported } from "dnacalc";
const engine = new Engine();
const book = engine.newWorkbook();
book.set("A1", "Price").set("B1", "Fee").set("B2", 10);
for (const formula of ["=1/0", '=STOCKHISTORY("MSFT", 46000)', "=150"]) {
    book.set("A2", formula);
    book.set("A3:B3", [[90, 5]]);
    const row = book.get("A2:B2");
    const price = row[0][0];
    console.log(formula, String(price), price === Unsupported, price instanceof CellError);
    if (price === Unsupported) console.log("Reason available", typeof book.why("A2") === "string");
    try {
        book.set("A3:B3", row);
    } catch (error) {
        console.log(error.name, error.message, "DnaCalcError", error instanceof DnaCalcError);
    }
    console.log("Destination", String(book.get("A3")), book.get("B3"));
}
engine.close();
