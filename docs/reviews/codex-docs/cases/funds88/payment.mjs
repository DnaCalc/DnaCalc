import {Engine} from "dnacalc";
import {readFileSync, writeFileSync} from "node:fs";

for (const name of ["pending","reverse","low","high","blank","error"]) {
    const engine = new Engine();
    const path = (name === "reverse" ? "pending" : name) + ".xlsx";
    const book = engine.openWorkbook(readFileSync(path), path);
    const src = ["Funds!R1C1:R3C2","Funds!R5C1:R7C2"];
    if (name === "reverse") src.reverse();
    book.calculate(true);
    try {
        console.log(name,book.application.get("Range","Payment!A1")
            .call("Consolidate",src,-4157,true,true,false));
        book.calculate(true);
        console.log(book.get("Payment!B7"), book.get("Payment!B9"));
        writeFileSync("node-" + name + ".xlsx",book.save());
    } catch (error) {
        if (name !== "reverse") throw error;
        console.log(name,error.message);
    } finally {
        engine.close();
    }
}
