import {Engine} from "dnacalc";
import {readFileSync,writeFileSync} from "node:fs";
for(const style of ["words","iso","long"]) {
    const engine = new Engine();
    const book = engine.openWorkbook(readFileSync("blank.xlsx"),"blank.xlsx");
    for(const [row,year] of [[2,2029],[3,2030]]) {
        book.enter("A"+row,style==="iso" ? year+"-01-31" : "31 Jan "+year);
        const cell=book.application.get("Range","A"+row);
        if(style==="long") cell.set("NumberFormat","d-mmm-yyyy");
        const text=cell.get("Text");
        book.enter("B"+row,text);
        console.log(style,text,book.get("A"+row),book.get("B"+row),engine.VALUE(text));
    }
    book.calculate(true);
    console.log(book.get("D3:F3"),book.get("E4"));
    writeFileSync("js-"+style+".xlsx",book.save());
    engine.close();
}
