import {Engine} from "dnacalc";
import {readFileSync,writeFileSync} from "node:fs";

for (const [src,target,value,dest] of [["estimate","Approved",160,"js-approved"],
                                       ["approved","Estimate",110,"js-estimate"]]) {
    const engine = new Engine();
    const book = engine.openWorkbook(readFileSync(src+".xlsx"),src+".xlsx");
    const app = book.application;
    const show = (label,a) => console.log(label,a.get("ActiveSheet").get("Name"),a.get("Range","B2").get("Value2"));
    show("Initial",app);
    app.get("ActiveWorkbook").get("Worksheets",target).call("Activate");
    app.get("Range","B2").set("Value2",value);
    show("Saving",app);
    writeFileSync(dest+".xlsx",book.save());
    engine.close();
    const check = new Engine();
    const again = check.openWorkbook(readFileSync(dest+".xlsx"),dest+".xlsx");
    show("Reopened",again.application);
    console.log("Estimate",again.get("Estimate!B2"),"Approved",again.get("Approved!B2"));
    check.close();
}
