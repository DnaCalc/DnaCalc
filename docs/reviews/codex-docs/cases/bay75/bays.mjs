import {Engine} from "dnacalc";
import {readFileSync, writeFileSync} from "node:fs";
for (const mode of ["before","after"]) {
    const engine = new Engine();
    const book = engine.openWorkbook(readFileSync("literal.xlsx"),"literal.xlsx");
    const sheet = book.application.get("ActiveSheet");
    sheet.call("ChartObjects",1).call("Delete");
    if (mode === "after") book.set("A3", '="2"');
    book.calculate(true);
    const chart = sheet.call("ChartObjects").call("Add",6,98,354,198).get("Chart");
    chart.call("SetSourceData",sheet.get("Range","A1:B4"),2);
    chart.set("ChartType",51);
    chart.set("HasTitle",true);
    chart.get("ChartTitle").set("Text","Pallets per bay");
    chart.set("HasLegend",true);
    if (mode === "before") book.set("A3", '="2"');
    book.calculate(true);
    const n = chart.call("SeriesCollection").get("Count");
    const series = chart.call("SeriesCollection",n);
    console.log(mode,n,series.get("Name"),series.get("XValues")[0].join(","),series.get("Values")[0].join(","),book.get("C2"));
    writeFileSync("js-"+mode+".xlsx",book.save());
    engine.close();
}
