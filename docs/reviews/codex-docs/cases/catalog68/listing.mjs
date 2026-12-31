import { Engine } from "dnacalc";
import { readFileSync, writeFileSync } from "node:fs";
for (const mode of ["product", "price", "both", "values"]) {
    const engine = new Engine();
    const book = engine.openWorkbook(readFileSync("order.xlsx"), "order.xlsx");
    if (mode === "price") book.set("B4", "=E8+5").set("A4", "Tea");
    if (mode === "product") book.set("A4", "Tea").set("B4", "=E8+5");
    if (mode === "both") {
        book.enter("A4", "Tea");
        book.enter("B4", "=E8+5");
    }
    if (mode === "values") book.set("A4:B4", [["Tea",65]]);
    console.log(mode, book.get("A4:B4"), book.get("E4:E7"));
    writeFileSync("js-" + mode + ".xlsx", book.save());
    engine.close();
}
