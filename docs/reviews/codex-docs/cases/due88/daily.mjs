import { Engine } from "dnacalc";
import { readFileSync, writeFileSync } from "node:fs";

for (const base of ["due","time"]) {
    for (const [method,kind] of Object.entries({days:5,auto:0,series:2,linear:null})) {
        const engine = new Engine();
        const path = base + ".xlsx";
        const book = engine.openWorkbook(readFileSync(path),path);
        const source = book.application.get("Range","A2");
        const target = book.application.get("Range","A2:A5");
        if (kind === null) target.call("DataSeries",2,3,1,1);
        else source.call("AutoFill",target,kind);
        book.calculate(true);
        console.log(base,method,book.get("A2:A5"),book.get("C7"));
        writeFileSync("node-"+base+"-"+method+".xlsx",book.save());
        engine.close();
    }
}
