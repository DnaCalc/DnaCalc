import { Engine } from "dnacalc";
import { readFileSync, writeFileSync } from "node:fs";

for (const mode of ["late", "full", "first"]) {
    const e = new Engine();
    const b = e.newWorkbook();
    const app = b.application;
    if (mode === "first") app.get("ActiveWorkbook").set("Date1904", true);
    b.set("A1:E1", [["Amount", "Due", "Cutoff", "Due before", "Cutoff year"]]);
    app.get("Range", "A1:E2").set("ColumnWidth", 17);
    app.get("Range", "B2:C2").set("NumberFormat", "yyyy-mm-dd");
    b.set("A2", 1200).set("C2", "=DATE(2027,1,1)");
    b.set("D2", "=IF(B2<C2,A2,0)").set("E2", "=YEAR(C2)");
    console.log(mode, app.get("Calculation"), b.get("C2"));
    if (mode !== "first") app.get("ActiveWorkbook").set("Date1904", true);
    b.enter("B2", "1 Feb 2027");
    b.calculate(mode === "full");
    console.log(b.get("A2:E2"), app.get("Range", "C2").get("Text"));
    const name = "js-" + mode + ".xlsx";
    writeFileSync(name, b.save());
    e.close();
    const check = new Engine();
    console.log("Reopened", check.openWorkbook(readFileSync(name), name).get("A2:E2"));
    check.close();
}
