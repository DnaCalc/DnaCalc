import { Engine } from "dnacalc";
import { readFileSync, writeFileSync } from "node:fs";

for (const [name,stop] of Object.entries({stop:0.115,length:null,below:0.1149,above:0.1151})) {
    const engine = new Engine();
    const book = engine.openWorkbook(readFileSync("loan.xlsx"),"loan.xlsx");
    const target = book.application.get("Range","A9:A18");
    const values = [2,-4132,1,0.0025];
    if (stop !== null) values.push(stop);
    target.call("DataSeries",...values);
    book.calculate(true);
    console.log(name,book.get("A18"),book.get("B20:B22"));
    writeFileSync("node-"+name+".xlsx",book.save());
    engine.close();
}
