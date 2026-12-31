import {Engine, DnaCalcError, Unsupported} from "dnacalc";
import {readFileSync, writeFileSync} from "node:fs";
for (const mode of ["first", "heading", "calculate"]) {
    const engine = new Engine();
    const source = engine.openWorkbook(readFileSync("holdings.xlsx"), "holdings.xlsx");
    if (mode === "heading") console.log(source.get("A1"));
    if (mode === "calculate") source.calculate(true);
    const app = source.application;
    console.log(mode, app.get("Calculation"), app.get("CalculationState"));
    try {
        const amount = app.call("Evaluate", "=IF(ISNUMBER(C2),C2+D2,NA())");
        console.log(amount, app.get("Range", "A2").get("Value2"), app.get("Range", "C2").get("Text"));
        const report = engine.newWorkbook();
        report.set("A1:B1", [["Including fee", amount]]);
        writeFileSync("js-quote.xlsx", report.save());
    } catch (error) {
        if (!(error instanceof DnaCalcError)) throw error;
        console.log("refused", error.message);
    }
    console.log(source.get("A2:D2"));
    if (source.get("C2") !== Unsupported) throw Error("Expected refusal");
    engine.close();
}
