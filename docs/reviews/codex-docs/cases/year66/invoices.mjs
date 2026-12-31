import {Engine, toSerial} from "dnacalc";
import {readFileSync, writeFileSync} from "node:fs";

for (const name of ["batch", "prior", "tag"]) {
  for (const year of [2026, 2027, 2028]) {
    const day = year === 2026 ? new Date(2026,11,31,12) : new Date(year,0,1,12);
    const e = new Engine({processor:"amd", now:toSerial(day)});
    const file = name+"2026.xlsx";
    const b = e.openWorkbook(readFileSync(file), file);
    b.calculate(true);
    const codes = [b.get("A2"), b.get("A3")];
    const charges = [750,250];
    console.log(name,year,b.get("B4"),b.get("C4"),b.get("D4"),
                ...codes.map(key => e.SUMIF(codes, key, charges)),
                ...codes.map(key => e.XLOOKUP(key, codes, charges)));
    writeFileSync("node-"+name+year+".xlsx", b.save());
    e.close();
  }
}
