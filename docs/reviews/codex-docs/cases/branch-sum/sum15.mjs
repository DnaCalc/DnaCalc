import {Engine} from "dnacalc";
import {writeFileSync} from "node:fs";

const engine = new Engine();
const north = engine.newWorkbook();
const south = engine.newWorkbook();
north.set("B2:B3", [100, 200]);
south.set("B2:B3", [400, 500]);
const a = north.application, b = south.application;
const x = a.get("Range", "B2:B3"), y = b.get("Range", "B2:B3");
console.log(x.get("Value2"), y.get("Value2"));
const report = engine.newWorkbook();
report.set("A1:D1", [["Via", "North + South", "South + North", "Values"]]);
for (const [row, label, app] of [[2,"North",a], [3,"South",b]]) {
    const functions = app.get("WorksheetFunction");
    const totals = [functions.call("Sum", x, y), functions.call("Sum", y, x),
                    functions.call("Sum", x.get("Value2"), y.get("Value2"))];
    console.log(label, totals);
    report.set("A"+row+":D"+row, [[label, ...totals]]);
}
console.log(x.get("Value2"), y.get("Value2"));
writeFileSync("js-totals.xlsx", report.save());
engine.close();
