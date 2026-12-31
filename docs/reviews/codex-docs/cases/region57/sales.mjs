import { Engine, Unsupported } from "dnacalc";
import { readFileSync, writeFileSync } from "node:fs";

for (const tag of ["original", "missing", "single", "error", "blank", "zero"]) {
    const engine = new Engine();
    const file = tag + ".xlsm";
    const source = engine.openWorkbook(readFileSync(file), file);
    source.calculate(true);
    const chart = source.application.get("ActiveSheet").call("ChartObjects", "Region chart").get("Chart");
    const series = chart.call("SeriesCollection", 1);
    const row = series.get("Values");
    console.log(tag, source.get("B5") === Unsupported, String(source.get("F5")), row, String(engine.SUM(row)));
    const report = engine.newWorkbook();
    report.set("A1:F1", [["Region", "Q1", "Q2", "Q3", "Q4", "Year"]]);
    report.set("A2", series.get("Name"));
    report.set("B2:E2", row);
    report.set("F2", "=SUM(B2:E2)");
    report.calculate(true);
    console.log("report", String(report.get("F2")));
    writeFileSync("js-" + tag + ".xlsx", report.save());
    engine.close();
}
