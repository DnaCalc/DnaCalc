import { Engine } from "dnacalc";
import { readFileSync, writeFileSync } from "node:fs";

for (const mode of ["keep", "axis", "line", "invalid"]) {
    const engine = new Engine();
    const book = engine.openWorkbook(readFileSync("sales.xlsx"), "sales.xlsx");
    book.set("C4", 420);
    const chart = book.application.get("ActiveSheet").call("ChartObjects", 1).get("Chart");
    const sales = chart.call("SeriesCollection", 2);
    try {
        if (mode === "axis") sales.set("AxisGroup", 2);
        if (mode === "line") sales.set("ChartType", 4);
        if (mode === "invalid") sales.set("AxisGroup", 3);
    } catch (why) {
        console.log("refused", why.message);
    }
    console.log(mode, sales.get("Name"), sales.get("AxisGroup"), sales.get("ChartType"), book.get("C5"));
    book.calculate(true);
    writeFileSync("js-" + mode + ".xlsx", book.save());
    engine.close();
}
